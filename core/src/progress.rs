//! Time left for long jobs, from the bytes really written and the speed measured so far.
//!
//! The speed is a moving average over the last seconds, smoothed once more, so the estimate does
//! not jump from one file to the next. Nothing is shown at the start: an estimate needs a few
//! files or about five seconds of work behind it.

use std::collections::VecDeque;
use std::time::Instant;

/// Seconds of history the speed is averaged over.
const WINDOW: f64 = 20.0;
/// Files, or seconds, of work needed before an estimate is shown.
const MIN_ITEMS: usize = 3;
const MIN_SECONDS: f64 = 5.0;
/// How much of the previous estimate of the speed is kept at each update.
const KEEP: f64 = 0.6;

#[derive(Debug, Clone)]
pub struct Tracker {
    started: Instant,
    samples: VecDeque<(f64, u64)>,
    smoothed: Option<f64>,
    items_done: usize,
}

impl Default for Tracker {
    fn default() -> Self {
        Self::new()
    }
}

impl Tracker {
    pub fn new() -> Self {
        Self {
            started: Instant::now(),
            samples: VecDeque::new(),
            smoothed: None,
            items_done: 0,
        }
    }

    /// The estimate in seconds, now. `items_done` is the number of files finished.
    pub fn tick(&mut self, bytes_done: u64, bytes_total: u64, items_done: usize) -> Option<u64> {
        self.update(
            self.started.elapsed().as_secs_f64(),
            bytes_done,
            bytes_total,
            items_done,
        )
    }

    /// Like [`Tracker::tick`] with the time given, so a test can simulate any speed.
    pub fn update(
        &mut self,
        now: f64,
        bytes_done: u64,
        bytes_total: u64,
        items_done: usize,
    ) -> Option<u64> {
        self.items_done = self.items_done.max(items_done);
        if self
            .samples
            .back()
            .is_none_or(|&(t, b)| now > t && bytes_done >= b)
        {
            self.samples.push_back((now, bytes_done));
        }
        while self.samples.len() > 2 && self.samples.front().is_some_and(|&(t, _)| now - t > WINDOW)
        {
            self.samples.pop_front();
        }
        let (&(t0, b0), &(t1, b1)) = (self.samples.front()?, self.samples.back()?);
        if t1 > t0 && b1 > b0 {
            let rate = (b1 - b0) as f64 / (t1 - t0);
            self.smoothed = Some(match self.smoothed {
                Some(old) => KEEP * old + (1.0 - KEEP) * rate,
                None => rate,
            });
        }
        let ready = self.items_done >= MIN_ITEMS || now >= MIN_SECONDS;
        let rate = self.smoothed?;
        if !ready || rate <= 0.0 || bytes_done == 0 {
            return None;
        }
        let left = bytes_total.saturating_sub(bytes_done) as f64 / rate;
        Some(left.ceil() as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A job of `total` bytes in `files` equal files at a constant `speed` (bytes/s).
    fn run(speed: f64, files: u64, total: u64) -> Vec<Option<u64>> {
        let mut t = Tracker::new();
        let per_file = total / files;
        (1..=files)
            .map(|i| {
                t.update(
                    i as f64 * per_file as f64 / speed,
                    i * per_file,
                    total,
                    i as usize,
                )
            })
            .collect()
    }

    #[test]
    fn nothing_is_shown_before_a_few_files_or_five_seconds() {
        let shown = run(1_000_000_000.0, 20, 2_000_000_000);
        assert_eq!(&shown[..2], &[None, None]);
        assert!(shown[2].is_some());
    }

    #[test]
    fn five_seconds_is_enough_with_big_files() {
        let mut t = Tracker::new();
        assert_eq!(t.update(1.0, 100, 1000, 1), None);
        assert_eq!(t.update(6.0, 600, 1000, 1), Some(4));
    }

    #[test]
    fn steady_speed_gives_the_right_time_left() {
        // 100 MB at 5 MB/s: after 10 of 20 files, 10 s are left.
        let shown = run(5_000_000.0, 20, 100_000_000);
        assert_eq!(shown[9], Some(10));
        assert_eq!(shown[19], Some(0));
    }

    #[test]
    fn a_speed_change_is_followed_without_jumping() {
        let mut t = Tracker::new();
        let mut now = 0.0;
        let mut done = 0u64;
        let total = 1_000_000_000u64;
        let mut shown = Vec::new();
        for i in 1..=30 {
            // The first half goes at 20 MB/s, then the USB port slows down to 5 MB/s.
            let speed = if i <= 15 { 20e6 } else { 5e6 };
            now += 10e6 / speed;
            done += 10_000_000;
            shown.push(t.update(now, done, total, i).unwrap_or(0));
        }
        // Right after the slowdown the estimate rises, but by less than the full step at once.
        let before = shown[14];
        let after = shown[15];
        assert!(after > before, "{before} -> {after}");
        let true_left = (total - 160_000_000) as f64 / 5e6;
        assert!(
            (after as f64) < true_left,
            "{after} should still lag behind {true_left}"
        );
        // And it ends up close to the truth.
        let last = *shown.last().unwrap();
        let true_last = (total - 300_000_000) as f64 / 5e6;
        assert!(
            (last as f64 - true_last).abs() / true_last < 0.1,
            "{last} vs {true_last}"
        );
    }

    #[test]
    fn a_very_fast_in_place_job_ends_at_zero() {
        let shown = run(1e9, 10, 50_000_000);
        assert_eq!(*shown.last().unwrap(), Some(0));
    }
}
