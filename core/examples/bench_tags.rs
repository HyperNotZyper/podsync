//! Times tag writes on a folder of FLAC files: the plain lofty write against the in-place write.
//! Usage: cargo run --release -p podsync-core --example bench_tags -- <folder with .flac files>
//! Writes to the files it is given, so point it at a scratch copy.

use podsync_core::tags::{write_checked, write_edit, TagEdit};
use std::time::Instant;

fn edit(n: u32) -> TagEdit {
    TagEdit {
        album: Some(format!("Drunken Goddess Reflux SOUNDTRACK {n}")),
        album_artist: Some("Aiobahn +81".into()),
        compilation: Some(false),
        ..Default::default()
    }
}

/// Bytes this process has written so far (Linux).
fn written() -> u64 {
    std::fs::read_to_string("/proc/self/io")
        .ok()
        .and_then(|t| {
            t.lines()
                .find_map(|l| l.strip_prefix("wchar: ")?.trim().parse().ok())
        })
        .unwrap_or(0)
}

fn main() {
    let dir = std::env::args().nth(1).expect("folder");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "flac"))
        .collect();
    files.sort();
    let mb = files
        .iter()
        .map(|f| std::fs::metadata(f).unwrap().len())
        .sum::<u64>() as f64
        / 1e6;
    println!("{} files, {:.0} MB", files.len(), mb);

    let w0 = written();
    let t = Instant::now();
    for f in &files {
        write_edit(f, &edit(1)).unwrap();
    }
    println!(
        "before (lofty): {:.3} s, {:.1} MB written",
        t.elapsed().as_secs_f64(),
        (written() - w0) as f64 / 1e6
    );

    let w0 = written();
    let t = Instant::now();
    for f in &files {
        write_checked(f, &edit(2), true).unwrap();
    }
    println!(
        "after, first change (padding added): {:.3} s, {:.1} MB written",
        t.elapsed().as_secs_f64(),
        (written() - w0) as f64 / 1e6
    );

    let w0 = written();
    let t = Instant::now();
    let mut in_place = 0;
    for f in &files {
        in_place += write_checked(f, &edit(3), true).unwrap().in_place as usize;
    }
    println!(
        "after, later changes: {:.3} s, {:.2} MB written, {in_place} of {} in place",
        t.elapsed().as_secs_f64(),
        (written() - w0) as f64 / 1e6,
        files.len()
    );
}
