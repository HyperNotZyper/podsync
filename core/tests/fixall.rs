//! Fix all: one combined preview, one batch choice, one album at a time, Undo all.

mod common;

use common::audio::{sine, wav};
use common::*;
use podsync_core::cache::ScanCache;
use podsync_core::fixall::{apply_fix_all, plan_fix_all, undo_all, Playable};
use podsync_core::library::{scan_ipod, Library};
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

fn scan(path: &Path) -> Library {
    scan_ipod(path, &mut ScanCache::default(), &mut |_| {})
}

/// Songs with no TRACKNUMBER whose file names carry the numbers: the track-number fix applies.
fn numbered(ipod: &Path, album: &str) {
    for (n, name) in ["01 One", "02 Two"].iter().enumerate() {
        let _ = n;
        cd_flac(
            &ipod.join(format!("Music/{album}/{name}.flac")),
            Tags {
                title: name,
                artist: "Band",
                album: Some(album),
                album_artist: Some("Band"),
                track: 0,
                ..Default::default()
            },
        );
    }
}

/// Songs with no numbers anywhere: PodSync cannot know the order, so it needs your input.
fn unclear(ipod: &Path) {
    for name in ["Alpha", "Beta"] {
        cd_flac(
            &ipod.join(format!("Music/Unclear/{name}.flac")),
            Tags {
                title: name,
                artist: "Band",
                album: Some("Unclear"),
                album_artist: Some("Band"),
                track: 0,
                ..Default::default()
            },
        );
    }
}

fn six_channels(ipod: &Path) {
    for n in 1..=2u32 {
        let p = wav(
            &ipod.join(format!("Music/Dookie/0{n} Song {n}.wav")),
            48_000,
            24,
            6,
            &sine(48_000, 24, 6, 0.3, &[440.0]),
        );
        tag(
            &p,
            Tags {
                title: &format!("Song {n}"),
                artist: "Green Day",
                album: Some("Dookie"),
                album_artist: Some("Green Day"),
                track: n,
                ..Default::default()
            },
        );
    }
}

fn run(
    ipod: &Library,
    ids: &[String],
    playable: Playable,
    backups: &Path,
    cancel: &AtomicBool,
    after_album: &mut dyn FnMut(usize),
) -> (podsync_core::fixall::BatchReport, Vec<String>) {
    let mut log = Vec::new();
    let mut seen = 0;
    let report = apply_fix_all(
        ipod,
        None,
        ids,
        playable,
        backups,
        cancel,
        &mut |l| log.push(l),
        &mut |p| {
            if p.index + 1 > seen {
                seen = p.index + 1;
                after_album(p.index);
            }
        },
    );
    (report, log)
}

fn ids(lib: &Library, names: &[&str]) -> Vec<String> {
    names
        .iter()
        .map(|n| {
            lib.albums
                .iter()
                .find(|a| a.title == *n)
                .unwrap()
                .id
                .clone()
        })
        .collect()
}

#[test]
fn the_preview_lists_fixable_albums_apart_from_the_ones_that_need_your_input() {
    let dir = tempfile::tempdir().unwrap();
    let ipod = fake_ipod(dir.path());
    numbered(&ipod, "Numbered");
    unclear(&ipod);
    six_channels(&ipod);
    let lib = scan(&ipod);
    let before = snapshot(&ipod);

    let plan = plan_fix_all(&lib, None, Playable::MakePlayable);
    let titles: Vec<_> = plan.albums.iter().map(|a| a.title.as_str()).collect();
    assert!(
        titles.contains(&"Numbered") && titles.contains(&"Dookie"),
        "{titles:?}"
    );
    assert!(!titles.contains(&"Unclear"));
    let unclear = plan
        .needs_input
        .iter()
        .find(|n| n.title == "Unclear")
        .unwrap();
    assert!(
        unclear.problems[0]
            .title
            .contains("Track numbers are missing"),
        "{:?}",
        unclear.problems
    );
    assert_eq!(unclear.folder.as_deref(), Some("Unclear"));
    assert!(unclear.problems.iter().all(|p| !p.title.ends_with('.')));
    assert!(plan.asks_playable);
    // Tag fixes have an Undo, conversions do not.
    let numbered = plan.albums.iter().find(|a| a.title == "Numbered").unwrap();
    assert!(numbered.items.iter().all(|i| i.undo));
    let dookie = plan.albums.iter().find(|a| a.title == "Dookie").unwrap();
    let convert = dookie
        .items
        .iter()
        .find(|i| i.problem == "unplayable")
        .unwrap();
    assert_eq!(convert.option, "convert");
    assert!(!convert.undo);
    assert!(plan.with_undo >= 1 && plan.without_undo == 1);
    assert!(plan.summary.contains("cannot"), "{}", plan.summary);
    assert!(plan.count() >= 2);
    // "Remove from iPod" is never part of it.
    assert!(plan
        .albums
        .iter()
        .flat_map(|a| &a.items)
        .all(|i| i.option != "remove"));
    // One batch choice: Save battery swaps the option.
    let battery = plan_fix_all(&lib, None, Playable::SaveBattery);
    let dookie = battery.albums.iter().find(|a| a.title == "Dookie").unwrap();
    assert!(dookie.items.iter().any(|i| i.option == "convert-battery"));
    assert_eq!(snapshot(&ipod), before, "planning writes nothing");
}

#[cfg(unix)]
#[test]
fn a_batch_fixes_one_album_at_a_time_continues_after_a_failure_and_undo_all_puts_it_back() {
    let dir = tempfile::tempdir().unwrap();
    let ipod = fake_ipod(dir.path());
    numbered(&ipod, "Alpha");
    numbered(&ipod, "Locked");
    numbered(&ipod, "Omega");
    let lib = scan(&ipod);
    let numbers = |album: &str| -> Vec<Option<u32>> {
        ["01 One.flac", "02 Two.flac"]
            .iter()
            .map(|f| {
                podsync_core::media::read_track(&ipod.join(format!("Music/{album}/{f}")))
                    .unwrap()
                    .track
            })
            .collect()
    };
    let before = numbers("Alpha");
    assert!(
        before.iter().all(|n| n.is_none() || *n == Some(0)),
        "{before:?}"
    );

    // "Locked" cannot be written: the batch goes on with the others.
    let locked = ipod.join("Music/Locked");
    for f in std::fs::read_dir(&locked).unwrap() {
        std::fs::set_permissions(f.unwrap().path(), std::fs::Permissions::from_mode(0o444))
            .unwrap();
    }
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();

    let backups = dir.path().join("backups");
    let wanted = ids(&lib, &["Alpha", "Locked", "Omega"]);
    let (report, log) = run(
        &lib,
        &wanted,
        Playable::MakePlayable,
        &backups,
        &AtomicBool::new(false),
        &mut |_| {},
    );
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();

    assert_eq!(report.subject, "3 albums");
    assert_eq!(report.results.len(), 3);
    assert_eq!((report.succeeded(), report.failed()), (2, 1));
    let bad = report.results.iter().find(|r| r.title == "Locked").unwrap();
    assert!(!bad.ok && !bad.errors.is_empty());
    assert!(
        report
            .results
            .iter()
            .find(|r| r.title == "Omega")
            .unwrap()
            .ok
    );
    assert_eq!(log.iter().filter(|l| l.starts_with("Fixed \"")).count(), 2);
    assert!(log
        .iter()
        .any(|l| l.starts_with("Could not fix \"Locked\"")));
    assert_eq!(report.backups.len(), 2);
    assert_eq!(
        numbers("Alpha"),
        [Some(1), Some(2)],
        "the fix wrote the track numbers"
    );
    assert_eq!(numbers("Omega"), [Some(1), Some(2)]);
    assert_eq!(numbers("Locked"), before, "the locked album is unchanged");

    // Undo all restores every album that had an Undo.
    let (undone, errors) = undo_all(&backups, &report.backups);
    assert_eq!((undone.len(), errors.len()), (2, 0), "{errors:?}");
    assert_eq!(numbers("Alpha"), before);
    assert_eq!(numbers("Omega"), before);
}

#[test]
fn cancel_stops_after_the_current_album_and_what_is_done_keeps_its_undo() {
    let dir = tempfile::tempdir().unwrap();
    let ipod = fake_ipod(dir.path());
    for a in ["A1", "A2", "A3"] {
        numbered(&ipod, a);
    }
    let lib = scan(&ipod);
    let backups = dir.path().join("backups");
    let cancel = AtomicBool::new(false);
    let wanted = ids(&lib, &["A1", "A2", "A3"]);
    // Cancel while the first album is being fixed.
    let (report, _) = run(
        &lib,
        &wanted,
        Playable::MakePlayable,
        &backups,
        &cancel,
        &mut |i| {
            if i == 0 {
                cancel.store(true, Ordering::Relaxed);
            }
        },
    );
    assert!(report.cancelled);
    assert_eq!(report.results.len(), 1, "the album in hand was finished");
    assert!(report.results[0].ok && report.results[0].backup.is_some());
    assert_eq!(report.not_started, 2);
    let (undone, errors) = undo_all(&backups, &report.backups);
    assert_eq!((undone.len(), errors.len()), (1, 0));
}

#[test]
fn a_conversion_in_a_batch_follows_the_one_batch_choice() {
    let dir = tempfile::tempdir().unwrap();
    let ipod = fake_ipod(dir.path());
    six_channels(&ipod);
    let lib = scan(&ipod);
    let backups = dir.path().join("backups");
    let wanted = ids(&lib, &["Dookie"]);
    let (report, _) = run(
        &lib,
        &wanted,
        Playable::SaveBattery,
        &backups,
        &AtomicBool::new(false),
        &mut |_| {},
    );
    assert_eq!(report.subject, "Dookie");
    assert!(report.results[0].ok, "{:?}", report.results[0]);
    assert!(report.backups.is_empty(), "a conversion has no Undo");
    // Converted to 16-bit stereo FLAC next to the songs.
    let lib = scan(&ipod);
    let t = &lib.albums[0].tracks[0];
    assert_eq!((t.bit_depth, t.channels), (Some(16), Some(2)));
}
