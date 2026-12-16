//! The Fix dialog's plan and its execution: plain-language problems with previews, nothing
//! written before the user confirms, one backup with Undo, conversion or removal on a choice.

mod common;

use common::audio::{sine, wav};
use common::*;
use podsync_core::cache::ScanCache;
use podsync_core::fixplan::{apply_fixes, plan_fixes, Choice, FixPlan, Side};
use podsync_core::library::{scan_ipod, Library};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

fn scan(path: &Path) -> Library {
    scan_ipod(path, &mut ScanCache::default(), &mut |_| {})
}

fn ext(ipod: &Path) -> std::collections::BTreeSet<String> {
    podsync_core::checks::installed_extensions(ipod)
}

fn plan_of(ipod: &Path, lib: &Library, i: usize) -> FixPlan {
    plan_fixes(
        &lib.albums[i],
        Side::Ipod,
        Some(ipod),
        Some(&ext(ipod)),
        None,
    )
}

fn apply(
    ipod: &Path,
    lib: &Library,
    plan: &FixPlan,
    choices: &[Choice],
    backups: &Path,
) -> (podsync_core::fixplan::FixReport, Vec<String>) {
    let mut log = Vec::new();
    let report = apply_fixes(
        ipod,
        &lib.albums[0],
        plan,
        choices,
        backups,
        &AtomicBool::new(false),
        &mut |l| log.push(l),
        &mut |_| {},
    )
    .unwrap();
    (report, log)
}

fn choose(problem: &str, option: &str) -> Choice {
    Choice {
        problem: problem.into(),
        option: option.into(),
    }
}

/// "Drunken Goddess Reflux SOUNDTRACK": names with numbers and apostrophes, no TRACKNUMBER tag,
/// and tags that make the iPod split it.
fn soundtrack(ipod: &Path) {
    let folder = ipod.join("Music/Drunken Goddess Reflux SOUNDTRACK");
    for (n, name) in ["001_DEMON'S_SHOT", "002_Drunken_Goddess", "003_NIGHT"]
        .iter()
        .enumerate()
    {
        let compilation = n == 1;
        let artist = if n == 2 {
            "Other Artist"
        } else {
            "Aiobahn +81"
        };
        let path = cd_flac(
            &folder.join(format!("{name}.flac")),
            Tags {
                title: name,
                artist,
                album: Some("Drunken Goddess Reflux SOUNDTRACK"),
                album_artist: if n == 0 { Some("Aiobahn +81") } else { None },
                compilation,
                track: 0,
                ..Default::default()
            },
        );
        let _ = path;
    }
}

#[test]
fn the_plan_describes_each_problem_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let ipod = fake_ipod(dir.path());
    soundtrack(&ipod);
    let before = snapshot(&ipod);
    let lib = scan(&ipod);
    let plan = plan_of(&ipod, &lib, 0);
    assert_eq!(snapshot(&ipod), before, "planning writes nothing");

    let numbers = plan
        .problems
        .iter()
        .find(|p| p.id == "track-numbers")
        .unwrap();
    assert_eq!(numbers.title, "Track numbers are missing");
    assert!(numbers.consequence.contains("wrong order"));
    assert_eq!(numbers.songs.len(), 3);
    let fix = &numbers.options[0];
    assert!(fix.safe && numbers.default_option.as_deref() == Some("from-names"));
    assert!(
        fix.preview.iter().any(|l| l.contains("DEMON'S_SHOT.flac")
            && l.contains("Track number from file name: 001 → 1")),
        "{:?}",
        fix.preview
    );

    let split = plan.problems.iter().find(|p| p.id == "split").unwrap();
    assert!(split.title.starts_with("Album would be split in"));
    assert!(
        split.options[0]
            .preview
            .iter()
            .any(|l| l.starts_with("Set ALBUMARTIST to Aiobahn +81 on 2 songs")),
        "{:?}",
        split.options[0].preview
    );
}

#[test]
fn fixing_the_track_numbers_writes_them_with_one_backup_and_undo_puts_them_back() {
    let dir = tempfile::tempdir().unwrap();
    let ipod = fake_ipod(dir.path());
    soundtrack(&ipod);
    let lib = scan(&ipod);
    let plan = plan_of(&ipod, &lib, 0);
    let backups = dir.path().join("backups");
    let (report, log) = apply(
        &ipod,
        &lib,
        &plan,
        &[choose("track-numbers", "from-names")],
        &backups,
    );
    assert_eq!(
        (report.problems_fixed, report.files_changed),
        (1, 3),
        "{:?}",
        report.errors
    );
    assert!(report.errors.is_empty() && !report.cancelled);
    assert_eq!(
        log.iter().filter(|l| l.starts_with("Tags of ")).count(),
        3,
        "one log line per file: {log:?}"
    );

    let after = scan(&ipod);
    let tracks: Vec<_> = after
        .albums
        .iter()
        .flat_map(|a| a.tracks.iter())
        .map(|t| (t.file_name.clone(), t.track))
        .collect();
    assert!(tracks.contains(&("001_DEMON'S_SHOT.flac".to_string(), Some(1))));
    assert!(tracks.contains(&("003_NIGHT.flac".to_string(), Some(3))));
    assert!(plan_fixes(
        &after.albums[0],
        Side::Ipod,
        Some(&ipod),
        Some(&ext(&ipod)),
        None
    )
    .problems
    .iter()
    .all(|p| p.id != "track-numbers"));

    // Undo.
    let id = report.backup.unwrap().id;
    podsync_core::tags::undo(&backups, &id).unwrap();
    assert!(scan(&ipod)
        .albums
        .iter()
        .flat_map(|a| a.tracks.iter())
        .all(|t| t.track == Some(0) || t.track.is_none()));
}

#[test]
fn several_fixes_make_one_backup_and_leave_nothing_to_fix() {
    let dir = tempfile::tempdir().unwrap();
    let ipod = fake_ipod(dir.path());
    soundtrack(&ipod);
    let lib = scan(&ipod);
    let plan = plan_of(&ipod, &lib, 0);
    let choices: Vec<_> = plan
        .problems
        .iter()
        .filter_map(|p| Some(choose(&p.id, p.default_option.as_deref()?)))
        .collect();
    assert!(choices.len() >= 2);
    let (report, _) = apply(&ipod, &lib, &plan, &choices, &dir.path().join("backups"));
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(
        std::fs::read_dir(dir.path().join("backups"))
            .unwrap()
            .count(),
        1,
        "one backup for all tag changes"
    );
    let after = scan(&ipod);
    assert_eq!(after.albums.len(), 1, "the iPod no longer splits the album");
    let again = plan_fixes(
        &after.albums[0],
        Side::Ipod,
        Some(&ipod),
        Some(&ext(&ipod)),
        None,
    );
    assert!(
        again.problems.iter().all(|p| p.options.is_empty()),
        "{:?}",
        again.problems.iter().map(|p| &p.id).collect::<Vec<_>>()
    );
}

fn dookie(ipod: &Path) -> Vec<PathBuf> {
    let folder = ipod.join("Music/Dookie");
    (1..=2)
        .map(|n| {
            let p = wav(
                &folder.join(format!("0{n} Song {n}.wav")),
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
            )
        })
        .collect()
}

#[test]
fn a_song_the_ipod_cannot_play_offers_playable_battery_or_remove() {
    let dir = tempfile::tempdir().unwrap();
    let ipod = fake_ipod(dir.path());
    let files = dookie(&ipod);
    let lib = scan(&ipod);
    let plan = plan_of(&ipod, &lib, 0);
    let p = plan.problems.iter().find(|p| p.id == "unplayable").unwrap();
    assert_eq!(p.title, "2 songs cannot be played");
    assert_eq!(
        p.options.iter().map(|o| o.id.as_str()).collect::<Vec<_>>(),
        vec!["convert", "convert-battery", "remove"]
    );
    assert_eq!(
        p.default_option.as_deref(),
        Some("convert"),
        "Make it playable is ticked first"
    );
    assert_eq!(p.options[0].label, "Make it playable");
    assert_eq!(p.options[1].label, "Save battery");
    assert!(
        p.options[1].preview[0].contains("16-bit/48 kHz")
            && p.options[1].preview[0].contains("with dither"),
        "{:?}",
        p.options[1].preview
    );
    assert!(
        p.options[0].preview.last().unwrap().contains("afterwards"),
        "{:?}",
        p.options[0].preview
    );
    assert!(p.consequence.contains("more battery"));
    assert!(p.options.iter().all(|o| !o.safe));
    assert!(
        p.options[0].preview[0]
            .contains("Convert to 24-bit/48 kHz stereo (mixed down from 6 channels)"),
        "{:?}",
        p.options[0].preview
    );
    assert!(files.iter().all(|f| f.exists()));

    // Convert: replaced by checked stereo copies.
    let (report, _) = apply(
        &ipod,
        &lib,
        &plan,
        &[choose("unplayable", "convert")],
        &dir.path().join("backups"),
    );
    assert_eq!(
        (report.converted, report.problems_fixed),
        (2, 1),
        "{:?}",
        report.errors
    );
    let after = scan(&ipod);
    assert!(after.albums[0]
        .tracks
        .iter()
        .all(|t| t.channels == Some(2) && t.format == "FLAC"));
    assert!(plan_of(&ipod, &after, 0)
        .problems
        .iter()
        .all(|p| p.id != "unplayable"));
}

#[test]
fn removing_the_songs_deletes_only_those_files_inside_music() {
    let dir = tempfile::tempdir().unwrap();
    let ipod = fake_ipod(dir.path());
    let files = dookie(&ipod);
    cd_flac(
        &ipod.join("Music/Dookie/09 Fine.flac"),
        Tags {
            title: "Fine",
            artist: "Green Day",
            album: Some("Dookie"),
            album_artist: Some("Green Day"),
            track: 9,
            ..Default::default()
        },
    );
    let lib = scan(&ipod);
    let plan = plan_of(&ipod, &lib, 0);
    let (report, _) = apply(
        &ipod,
        &lib,
        &plan,
        &[choose("unplayable", "remove")],
        &dir.path().join("backups"),
    );
    assert_eq!((report.removed, report.problems_fixed), (2, 1));
    assert!(files.iter().all(|f| !f.exists()));
    assert!(ipod.join("Music/Dookie/09 Fine.flac").exists());
}

/// A fix that touches one song of an album is about that song, not the album.
#[test]
fn a_fix_on_one_song_names_the_song_and_on_several_the_album() {
    let dir = tempfile::tempdir().unwrap();
    let ipod = fake_ipod(dir.path());
    let files = dookie(&ipod);
    std::fs::remove_file(&files[1]).unwrap();
    cd_flac(
        &ipod.join("Music/Dookie/09 Fine.flac"),
        Tags {
            title: "Fine",
            artist: "Green Day",
            album: Some("Dookie"),
            album_artist: Some("Green Day"),
            track: 9,
            ..Default::default()
        },
    );
    let lib = scan(&ipod);
    let plan = plan_of(&ipod, &lib, 0);
    let (report, log) = apply(
        &ipod,
        &lib,
        &plan,
        &[choose("unplayable", "convert")],
        &dir.path().join("backups"),
    );
    assert_eq!(report.subject, "Song 1", "{report:?}");
    assert!(log.iter().all(|l| !l.contains("\"Dookie\"")), "{log:?}");
    assert!(log.iter().any(|l| l.contains("\"Song 1\"")), "{log:?}");

    // Several songs of the album: the album.
    let dir2 = tempfile::tempdir().unwrap();
    let ipod2 = fake_ipod(dir2.path());
    soundtrack(&ipod2);
    let lib2 = scan(&ipod2);
    let plan2 = plan_of(&ipod2, &lib2, 0);
    let (report2, _) = apply(
        &ipod2,
        &lib2,
        &plan2,
        &[choose("track-numbers", "from-names")],
        &dir2.path().join("backups"),
    );
    assert_eq!(report2.subject, "Drunken Goddess Reflux SOUNDTRACK");
    let desc = report2.backup.unwrap().description;
    assert!(desc.contains("Drunken Goddess Reflux SOUNDTRACK"), "{desc}");
}

#[test]
fn a_missing_extension_is_explained_without_a_fix_button() {
    let dir = tempfile::tempdir().unwrap();
    let ipod = fake_ipod(dir.path());
    std::fs::remove_file(ipod.join("Reprise/Extensions/flac.rvx")).unwrap();
    cd_flac(
        &ipod.join("Music/A/01 x.flac"),
        Tags {
            title: "x",
            artist: "A",
            album: Some("A"),
            track: 1,
            ..Default::default()
        },
    );
    let lib = scan(&ipod);
    let plan = plan_of(&ipod, &lib, 0);
    let p = plan
        .problems
        .iter()
        .find(|p| p.id == "extension-flac")
        .unwrap();
    assert!(p.options.is_empty() && p.title.contains("FLAC extension is not installed"));
    assert!(p.note.as_deref().unwrap().contains("RepriseOS Installer"));
}

#[test]
fn a_new_album_gets_tag_fixes_it_can_keep_for_the_sync() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("Music");
    for n in 1..=3u32 {
        cd_flac(
            &source.join(format!("Al/{n:02} s.flac")),
            Tags {
                title: "s",
                artist: "A",
                album: Some("Al"),
                album_artist: if n == 1 { None } else { Some("A") },
                compilation: n == 3,
                track: n,
                ..Default::default()
            },
        );
    }
    let lib = podsync_core::library::scan_source(&source, &mut ScanCache::default(), &mut |_| {});
    let plan = plan_fixes(&lib.albums[0], Side::Source, None, None, None);
    let split = plan.problems.iter().find(|p| p.id == "split").unwrap();
    assert!(
        !split.options[0].edits.is_empty(),
        "the edits are there for the sync to apply"
    );
}

#[test]
fn stopping_a_fix_says_what_was_done_and_what_was_not() {
    let dir = tempfile::tempdir().unwrap();
    let ipod = fake_ipod(dir.path());
    soundtrack(&ipod);
    let lib = scan(&ipod);
    let plan = plan_of(&ipod, &lib, 0);
    let cancel = AtomicBool::new(false);
    let report = apply_fixes(
        &ipod,
        &lib.albums[0],
        &plan,
        &[choose("track-numbers", "from-names")],
        &dir.path().join("backups"),
        &cancel,
        &mut |_| {},
        &mut |p| {
            if p.index == 1 && !p.file.is_empty() {
                cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        },
    )
    .unwrap();
    assert!(report.cancelled);
    assert_eq!(report.files_changed, 1);
    assert!(
        report
            .not_done
            .iter()
            .any(|l| l.contains("were left as they were")),
        "{:?}",
        report.not_done
    );
    assert_eq!(report.problems_fixed, 0);
}

/// The iPod copy has no cover but the music folder has a cover.jpg: the dialog says it is the
/// iPod copy that lacks one, offers the music folder's picture, and writes a safe cover.jpg.
#[test]
fn a_cover_in_the_music_folder_is_offered_for_an_ipod_copy_without_one() {
    let dir = tempfile::tempdir().unwrap();
    let ipod = fake_ipod(dir.path());
    soundtrack(&ipod);
    let music = dir.path().join("music");
    std::fs::create_dir_all(&music).unwrap();
    let source_cover = music.join("cover.jpg");
    std::fs::write(&source_cover, png(600, 600, [10, 20, 30])).unwrap();
    let lib = scan(&ipod);
    let album = &lib.albums[0];

    let without = plan_fixes(album, Side::Ipod, Some(&ipod), Some(&ext(&ipod)), None);
    let p = without
        .problems
        .iter()
        .find(|p| p.id == "no-cover")
        .unwrap();
    assert!(
        p.options.is_empty(),
        "nothing to copy when no cover exists anywhere"
    );

    let plan = plan_fixes(
        album,
        Side::Ipod,
        Some(&ipod),
        Some(&ext(&ipod)),
        Some(&source_cover),
    );
    let p = plan.problems.iter().find(|p| p.id == "no-cover").unwrap();
    assert!(p.title.contains("iPod folder"), "{}", p.title);
    assert!(
        p.consequence.contains("Your music folder has one"),
        "{}",
        p.consequence
    );
    assert_eq!(p.options[0].id, "cover");
    assert!(
        p.options[0].preview[0].contains("cover.jpg"),
        "{:?}",
        p.options[0].preview
    );
    assert!(!ipod
        .join("Music/Drunken Goddess Reflux SOUNDTRACK/cover.jpg")
        .exists());

    let (report, _) = apply(
        &ipod,
        &lib,
        &plan,
        &[choose("no-cover", "cover")],
        &dir.path().join("backups"),
    );
    assert_eq!(report.covers, 1, "{report:?}");
    let written =
        std::fs::read(ipod.join("Music/Drunken Goddess Reflux SOUNDTRACK/cover.jpg")).unwrap();
    assert!(podsync_core::cover::shows_well(&written));
    assert!(plan_of(&ipod, &scan(&ipod), 0)
        .problems
        .iter()
        .all(|p| p.id != "no-cover"));
}

/// "Save battery" turns the unplayable songs into 16-bit stereo FLAC in the same rate family.
#[test]
fn save_battery_makes_16_bit_stereo_flac() {
    let dir = tempfile::tempdir().unwrap();
    let ipod = fake_ipod(dir.path());
    dookie(&ipod);
    let lib = scan(&ipod);
    let plan = plan_of(&ipod, &lib, 0);
    let (report, _) = apply(
        &ipod,
        &lib,
        &plan,
        &[choose("unplayable", "convert-battery")],
        &dir.path().join("backups"),
    );
    assert_eq!(
        (report.converted, report.problems_fixed),
        (2, 1),
        "{:?}",
        report.errors
    );
    let after = scan(&ipod);
    assert!(after.albums[0].tracks.iter().all(|t| t.channels == Some(2)
        && t.bit_depth == Some(16)
        && t.sample_rate == Some(48_000)
        && t.format == "FLAC"));
}
