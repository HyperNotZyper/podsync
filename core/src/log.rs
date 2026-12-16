//! The sync log: every line also goes to ~/.local/share/podsync/logs/podsync-<date>.log.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// "2026-12-16" and "2026-12-16T14:03:22Z" for a time.
pub fn stamp(time: SystemTime) -> (String, String) {
    let secs = time
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let (y, m, d) = civil(secs.div_euclid(86_400));
    let s = secs.rem_euclid(86_400);
    let date = format!("{y:04}-{m:02}-{d:02}");
    let full = format!("{date}T{:02}:{:02}:{:02}Z", s / 3600, s / 60 % 60, s % 60);
    (date, full)
}

#[derive(Debug, Clone)]
pub struct SyncLog {
    dir: PathBuf,
}

impl SyncLog {
    pub fn new(dir: &Path) -> Self {
        Self {
            dir: dir.to_path_buf(),
        }
    }

    pub fn file_for_today(&self) -> PathBuf {
        let (date, _) = stamp(SystemTime::now());
        self.dir.join(format!("podsync-{date}.log"))
    }

    /// Appends one line with a timestamp; returns the line as written.
    /// A log that cannot be written never stops the work it describes.
    pub fn write(&self, message: &str) -> String {
        let (_, time) = stamp(SystemTime::now());
        let line = format!("[{time}] {message}");
        let _ = std::fs::create_dir_all(&self.dir);
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.file_for_today())
        {
            let _ = writeln!(file, "{line}");
        }
        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn dates() {
        let (date, full) = stamp(UNIX_EPOCH + Duration::from_secs(1_797_429_802));
        assert_eq!(date, "2026-12-16");
        assert_eq!(full, "2026-12-16T14:03:22Z");
        assert_eq!(stamp(UNIX_EPOCH).0, "1970-01-01");
        assert_eq!(
            stamp(UNIX_EPOCH + Duration::from_secs(951_782_400)).0,
            "2000-02-29"
        );
    }

    #[test]
    fn appends_lines() {
        let dir = tempfile::tempdir().unwrap();
        let log = SyncLog::new(dir.path());
        log.write("one");
        log.write("two");
        let text = std::fs::read_to_string(log.file_for_today()).unwrap();
        assert_eq!(text.lines().count(), 2);
        assert!(text.contains("] two"));
    }
}
