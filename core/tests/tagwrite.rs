//! Writing tags to files on the iPod: in place when the FLAC padding allows, progress, Cancel,
//! the log line per file, and the audio never touched.

mod common;

use common::audio;
use podsync_core::tags::{self, apply_with_backup_run, TagEdit};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

fn album_edit(album: &str) -> TagEdit {
    TagEdit {
        album: Some(album.into()),
        album_artist: Some("Aiobahn +81".into()),
        compilation: Some(false),
        ..Default::default()
    }
}

fn music(dir: &Path, n: usize) -> Vec<PathBuf> {
    let samples = audio::sine(44_100, 16, 2, 1.0, &[440.0]);
    (0..n)
        .map(|i| {
            audio::flac(
                &dir.join(format!("{i:02} song.flac")),
                44_100,
                16,
                2,
                &samples,
                4096,
            )
        })
        .collect()
}

/// The bytes after the metadata blocks: the audio frames.
fn audio_of(path: &Path) -> Vec<u8> {
    let b = std::fs::read(path).unwrap();
    let mut at = 4;
    loop {
        let last = b[at] & 0x80 != 0;
        let len = u32::from_be_bytes([0, b[at + 1], b[at + 2], b[at + 3]]) as usize;
        at += 4 + len;
        if last {
            return b[at..].to_vec();
        }
    }
}

fn run(
    edits: &[(PathBuf, TagEdit)],
    backups: &Path,
    cancel: &AtomicBool,
) -> (tags::TagOutcome, Vec<String>) {
    let mut log = Vec::new();
    let out = apply_with_backup_run(
        edits,
        backups,
        "Test",
        &|_| true,
        cancel,
        &mut |l| log.push(l),
        &mut |_| {},
    )
    .unwrap();
    (out, log)
}

#[test]
fn the_second_change_fits_in_the_padding_and_leaves_the_audio_alone() {
    let dir = tempfile::tempdir().unwrap();
    let files = music(&dir.path().join("a"), 1);
    let before = audio_of(&files[0]);
    let backups = dir.path().join("b");
    let no = AtomicBool::new(false);

    // The first change has no padding to use: the file is rewritten once, leaving 16 KB.
    let (first, _) = run(&[(files[0].clone(), album_edit("One"))], &backups, &no);
    assert_eq!((first.in_place, first.rewritten), (0, 1));
    let size = std::fs::metadata(&files[0]).unwrap().len();

    // From then on the tags fit: same file size, same audio, only the head is written.
    let (second, log) = run(
        &[(
            files[0].clone(),
            album_edit("Another album with a much longer name than before"),
        )],
        &backups,
        &no,
    );
    assert_eq!((second.in_place, second.rewritten), (1, 0));
    assert_eq!(std::fs::metadata(&files[0]).unwrap().len(), size);
    assert_eq!(audio_of(&files[0]), before);
    assert!(
        log[0].contains("in place") && log[0].contains("a/00 song.flac"),
        "{}",
        log[0]
    );

    let snap = tags::snapshot(&files[0]).unwrap();
    assert_eq!(
        snap.album.as_deref(),
        Some("Another album with a much longer name than before")
    );
    assert_eq!(snap.album_artist.as_deref(), Some("Aiobahn +81"));
    // The file still decodes to the same audio.
    let (_, _, samples) = podsync_core::convert::decode_all(&files[0]).unwrap();
    assert_eq!(samples.len(), 44_100 * 2);
}

#[test]
fn a_tag_too_big_for_the_padding_rewrites_once_and_makes_room_again() {
    let dir = tempfile::tempdir().unwrap();
    let files = music(dir.path(), 1);
    let backups = dir.path().join("b");
    let no = AtomicBool::new(false);
    let before = audio_of(&files[0]);
    run(&[(files[0].clone(), album_edit("x"))], &backups, &no);
    let huge = "y".repeat(40_000);
    let (out, log) = run(
        &[(
            files[0].clone(),
            TagEdit {
                genre: Some(huge.clone()),
                ..Default::default()
            },
        )],
        &backups,
        &no,
    );
    assert_eq!(out.rewritten, 1);
    assert!(log[0].contains("rewrote the whole file"));
    assert_eq!(audio_of(&files[0]), before);
    assert_eq!(
        tags::snapshot(&files[0]).unwrap().genre.as_deref(),
        Some(huge.as_str())
    );
    let (again, _) = run(&[(files[0].clone(), album_edit("z"))], &backups, &no);
    assert_eq!(again.in_place, 1);
}

#[test]
fn files_in_the_music_folder_are_not_given_extra_padding() {
    let dir = tempfile::tempdir().unwrap();
    let files = music(dir.path(), 1);
    let size = std::fs::metadata(&files[0]).unwrap().len();
    tags::apply_to_backup(
        &[(files[0].clone(), album_edit("Source"))],
        &dir.path().join("b"),
        "Source",
        false,
    )
    .unwrap();
    let grown = std::fs::metadata(&files[0]).unwrap().len() - size;
    assert!(grown < 16 * 1024, "grew by {grown} bytes");
    assert_eq!(
        tags::snapshot(&files[0]).unwrap().album.as_deref(),
        Some("Source")
    );
}

#[test]
fn undo_restores_the_tags_after_in_place_writes() {
    let dir = tempfile::tempdir().unwrap();
    let files = music(dir.path(), 2);
    let backups = dir.path().join("b");
    let no = AtomicBool::new(false);
    let edits: Vec<_> = files
        .iter()
        .map(|f| (f.clone(), album_edit("Merged")))
        .collect();
    let before: Vec<_> = files.iter().map(|f| tags::snapshot(f).unwrap()).collect();
    let (out, _) = run(&edits, &backups, &no);
    let id = out.backup.unwrap().id;
    tags::undo(&backups, &id).unwrap();
    let after: Vec<_> = files.iter().map(|f| tags::snapshot(f).unwrap()).collect();
    assert_eq!(before, after);
}

#[test]
fn progress_counts_files_and_bytes_and_ends_at_the_total() {
    let dir = tempfile::tempdir().unwrap();
    let files = music(dir.path(), 4);
    let edits: Vec<_> = files.iter().map(|f| (f.clone(), album_edit("P"))).collect();
    let mut events = Vec::new();
    let no = AtomicBool::new(false);
    apply_with_backup_run(
        &edits,
        &dir.path().join("b"),
        "P",
        &|_| true,
        &no,
        &mut |_| {},
        &mut |p| events.push(p),
    )
    .unwrap();
    assert_eq!(events.first().unwrap().index, 0);
    assert!(events.iter().all(|e| e.count == 4));
    let last = events.last().unwrap();
    assert_eq!((last.index, last.bytes_done), (4, last.bytes_total));
    assert_eq!(last.eta_secs, Some(0));
    assert!(events
        .windows(2)
        .all(|w| w[0].bytes_done <= w[1].bytes_done));
}

#[test]
fn cancel_in_the_middle_keeps_finished_files_and_leaves_the_rest_alone() {
    let dir = tempfile::tempdir().unwrap();
    let files = music(dir.path(), 5);
    let backups = dir.path().join("b");
    let edits: Vec<_> = files
        .iter()
        .map(|f| (f.clone(), album_edit("Half")))
        .collect();
    let original: Vec<_> = files.iter().map(|f| tags::snapshot(f).unwrap()).collect();
    let cancel = AtomicBool::new(false);
    let mut log = Vec::new();
    // Cancel is pressed while the third file (index 2) is being written.
    let out = apply_with_backup_run(
        &edits,
        &backups,
        "Half",
        &|_| true,
        &cancel,
        &mut |l| log.push(l),
        &mut |p| {
            if p.index == 2 && !p.file.is_empty() {
                cancel.store(true, Ordering::Relaxed);
            }
        },
    )
    .unwrap();
    assert!(out.cancelled);
    assert_eq!((out.done, out.total), (2, 5));
    for (i, f) in files.iter().enumerate() {
        let now = tags::snapshot(f).unwrap();
        if i < 2 {
            assert_eq!(
                now.album.as_deref(),
                Some("Half"),
                "file {i} should be done"
            );
        } else {
            assert_eq!(now, original[i], "file {i} should be as it was");
        }
    }
    assert!(log
        .iter()
        .any(|l| l.contains("stopped; put back as it was")));
    // The backup lists just the two finished files, and Undo puts them back.
    let backup = out.backup.unwrap();
    assert_eq!(backup.entries.len(), 2);
    tags::undo(&backups, &backup.id).unwrap();
    for (f, o) in files.iter().zip(&original) {
        assert_eq!(&tags::snapshot(f).unwrap(), o);
    }
}

#[test]
fn cancel_before_anything_is_written_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let files = music(dir.path(), 2);
    let edits: Vec<_> = files
        .iter()
        .map(|f| (f.clone(), album_edit("Never")))
        .collect();
    let cancel = AtomicBool::new(true);
    let (out, _) = run(&edits, &dir.path().join("b"), &cancel);
    assert!(out.cancelled && out.done == 0 && out.backup.is_none());
    assert!(std::fs::read_dir(dir.path().join("b"))
        .unwrap()
        .next()
        .is_none());
}

#[test]
fn every_file_gets_a_log_line_with_its_name_change_and_duration() {
    let dir = tempfile::tempdir().unwrap();
    let files = music(dir.path(), 3);
    let edits: Vec<_> = files
        .iter()
        .map(|f| (f.clone(), album_edit("Logged")))
        .collect();
    let no = AtomicBool::new(false);
    let (_, log) = run(&edits, &dir.path().join("b"), &no);
    assert_eq!(log.len(), 3);
    for (line, name) in log.iter().zip(["00", "01", "02"]) {
        assert!(
            line.starts_with("Tags of ") && line.contains(&format!("{name} song.flac")),
            "{line}"
        );
        assert!(
            line.contains("ALBUM → Logged") && line.contains("ALBUMARTIST → Aiobahn +81"),
            "{line}"
        );
        assert!(
            line.contains("rewrote the whole file") || line.contains("in place"),
            "{line}"
        );
        assert!(line.contains(" s."), "{line}");
    }
}
