//! Syncing hi-res music: the warning for songs the iPod cannot play, the converted copies, the
//! order taken from file names, adding part of an album, and repairing what is already on the iPod.

mod common;

use common::audio::{sine, wav};
use common::*;
use podsync_core::cache::ScanCache;
use podsync_core::checks::run_checks;
use podsync_core::convert::Mode;
use podsync_core::fixes::{
    convert_on_ipod, plan_convert_on_ipod, remove_tracks, unplayable_on_ipod,
};
use podsync_core::library::{
    mark_on_ipod, scan_ipod, scan_source, AlbumStatus, IssueKind, Library,
};
use podsync_core::media::read_track;
use podsync_core::plan::{plan_sync, SyncOptions, SyncPlan, Unplayable};
use podsync_core::sync::{execute, Phase, SyncReport};
use podsync_core::trackorder::Order;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

const FREE: u64 = 10 * 1024 * 1024 * 1024;

fn scan(path: &Path, ipod: bool) -> Library {
    let mut cache = ScanCache::default();
    if ipod {
        scan_ipod(path, &mut cache, &mut |_| {})
    } else {
        scan_source(path, &mut cache, &mut |_| {})
    }
}

fn tags<'a>(title: &'a str, track: u32) -> Tags<'a> {
    Tags {
        title,
        artist: "Green Day",
        album: Some("Dookie"),
        album_artist: Some("Green Day"),
        track,
        ..Default::default()
    }
}

/// Dookie in 24-bit/192 kHz (what the user found on their iPod) next to a CD-quality album.
fn dookie(dir: &Path) -> PathBuf {
    let source = dir.join("Music");
    for (n, title) in [(1, "Burnout"), (2, "Having a Blast")] {
        let path = wav(
            &source.join(format!("Dookie/{n:02} {title}.wav")),
            192_000,
            24,
            2,
            &sine(192_000, 24, 2, 0.5, &[440.0]),
        );
        tag(&path, tags(title, n));
    }
    cd_flac(
        &source.join("Other/01 Fine.flac"),
        Tags {
            title: "Fine",
            artist: "Someone",
            album: Some("Other"),
            track: 1,
            ..Default::default()
        },
    );
    source
}

fn run(plan: &SyncPlan, backups: &Path) -> (SyncReport, Vec<(Phase, usize, usize)>, Vec<String>) {
    let mut log = Vec::new();
    let mut phases = Vec::new();
    let report = execute(
        plan,
        backups,
        &AtomicBool::new(false),
        &mut |l| log.push(l),
        &mut |p| phases.push((p.phase, p.convert_index, p.convert_count)),
    );
    (report, phases, log)
}

fn options() -> SyncOptions {
    SyncOptions {
        write_covers: false,
        ..Default::default()
    }
}

#[test]
fn songs_the_ipod_cannot_play_are_warned_about_before_anything_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let source = dookie(dir.path());
    let ipod = fake_ipod(dir.path());
    let lib = scan(&source, false);
    let ipod_lib = scan(&ipod, true);
    let before = snapshot(dir.path());

    let plan = plan_sync(&ipod, &lib.albums, &ipod_lib, FREE, &options());
    assert!(plan.needs_decision, "no choice yet");
    assert_eq!(plan.affected.len(), 2);
    let first = &plan.affected[0];
    assert_eq!(
        (first.album.as_str(), first.file_name.as_str()),
        ("Dookie", "01 Burnout.wav")
    );
    assert_eq!(first.quality, "WAV · 24-bit · 192 kHz");
    assert!(first.convertible);
    assert_eq!(
        first.conversion.as_deref(),
        Some("converted: 24-bit/192 kHz → 24-bit/96 kHz")
    );
    assert!(
        first.reasons[0].contains("Above 96 kHz"),
        "{:?}",
        first.reasons
    );
    // Until the user chooses, the songs are not copied; the fine album is.
    assert_eq!(plan.copy_count, 1);
    assert_eq!(plan.skip_count, 2);
    assert_eq!(snapshot(dir.path()), before, "planning writes nothing");
}

#[test]
fn skipping_leaves_the_songs_out_and_asks_no_more() {
    let dir = tempfile::tempdir().unwrap();
    let source = dookie(dir.path());
    let ipod = fake_ipod(dir.path());
    let lib = scan(&source, false);
    let plan = plan_sync(
        &ipod,
        &lib.albums,
        &scan(&ipod, true),
        FREE,
        &SyncOptions {
            unplayable: Some(Unplayable::Skip),
            ..options()
        },
    );
    assert!(!plan.needs_decision);
    assert_eq!(
        (plan.copy_count, plan.convert_count, plan.skip_count),
        (1, 0, 2)
    );
    let skipped = plan
        .albums
        .iter()
        .flat_map(|a| &a.skipped)
        .find(|s| s.reason.contains("Above 96 kHz"))
        .unwrap();
    assert!(
        skipped.reason.ends_with("Skipped at your request."),
        "{}",
        skipped.reason
    );
}

#[test]
fn converting_makes_a_copy_on_the_ipod_and_never_touches_the_original() {
    let dir = tempfile::tempdir().unwrap();
    let source = dookie(dir.path());
    let ipod = fake_ipod(dir.path());
    let lib = scan(&source, false);
    let plan = plan_sync(
        &ipod,
        &lib.albums,
        &scan(&ipod, true),
        FREE,
        &SyncOptions {
            unplayable: Some(Unplayable::Convert),
            ..options()
        },
    );
    assert!(!plan.needs_decision);
    assert_eq!((plan.copy_count, plan.convert_count), (3, 2));
    let copy = plan
        .albums
        .iter()
        .flat_map(|a| &a.copies)
        .find(|c| c.convert.is_some())
        .unwrap();
    assert_eq!(copy.rel, "/Music/Dookie/01 Burnout.flac");
    assert_eq!(
        copy.convert.as_ref().unwrap().description,
        "converted: 24-bit/192 kHz → 24-bit/96 kHz"
    );

    let originals = snapshot(&source);
    let (report, phases, log) = run(&plan, &dir.path().join("backups"));
    assert_eq!(
        (report.copied, report.converted, report.verified),
        (3, 2, 3),
        "{:?}",
        report.failed
    );
    assert!(report.failed.is_empty() && report.mismatched.is_empty());
    assert_eq!(snapshot(&source), originals, "the originals are untouched");
    assert!(log.iter().any(|l| l.contains("Converted and verified /Music/Dookie/01 Burnout.flac (converted: 24-bit/192 kHz → 24-bit/96 kHz)")), "{log:?}");
    // "Converting 1 of 2", then "2 of 2".
    let converting: Vec<_> = phases
        .iter()
        .filter(|p| p.0 == Phase::Convert)
        .map(|p| (p.1, p.2))
        .collect();
    assert!(
        converting.contains(&(1, 2)) && converting.contains(&(2, 2)),
        "{converting:?}"
    );
    assert!(!converting.iter().any(|(i, c)| *i > *c));

    let on_ipod = ipod.join("Music/Dookie/01 Burnout.flac");
    let track = read_track(&on_ipod).unwrap();
    assert_eq!(
        (
            track.sample_rate,
            track.bit_depth,
            track.title.as_deref(),
            track.track
        ),
        (Some(96_000), Some(24), Some("Burnout"), Some(1))
    );
    assert!(track.codec_problems.iter().all(|p| !p.skips()));
    assert!(!ipod.join("Music/Dookie/01 Burnout.wav").exists());
    // Syncing again finds the converted copies and adds nothing.
    let again_ipod = scan(&ipod, true);
    let mut albums = lib.albums.clone();
    mark_on_ipod(&mut albums, &again_ipod);
    let dookie_album = albums.iter().find(|a| a.title == "Dookie").unwrap();
    assert_eq!(
        (dookie_album.status.clone(), dookie_album.on_ipod),
        (AlbumStatus::OnIpod, 2)
    );
    let plan = plan_sync(
        &ipod,
        &albums,
        &again_ipod,
        FREE,
        &SyncOptions {
            unplayable: Some(Unplayable::Convert),
            ..options()
        },
    );
    assert_eq!(
        plan.copy_count,
        0,
        "everything is on the iPod now: {:?}",
        plan.albums
            .iter()
            .map(|a| (&a.title, a.copies.len()))
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_converted_file_is_never_written_over_an_existing_one() {
    let dir = tempfile::tempdir().unwrap();
    let source = dookie(dir.path());
    let ipod = fake_ipod(dir.path());
    std::fs::create_dir_all(ipod.join("Music/Dookie")).unwrap();
    std::fs::write(ipod.join("Music/Dookie/01 Burnout.flac"), b"keep me").unwrap();
    let lib = scan(&source, false);
    let ipod_lib = scan(&ipod, true);
    let plan = plan_sync(
        &ipod,
        &lib.albums,
        &ipod_lib,
        FREE,
        &SyncOptions {
            unplayable: Some(Unplayable::Convert),
            ..options()
        },
    );
    run(&plan, &dir.path().join("backups"));
    assert_eq!(
        std::fs::read(ipod.join("Music/Dookie/01 Burnout.flac")).unwrap(),
        b"keep me"
    );
}

#[test]
fn other_formats_are_skipped_with_a_clear_reason() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("Music");
    common::formats::wavpack(
        &source.join("A/01 Hi.wv"),
        Tags {
            title: "Hi",
            artist: "X",
            album: Some("A"),
            track: 1,
            ..Default::default()
        },
        192_000,
        24,
        5,
    );
    let ipod = fake_ipod(dir.path());
    let lib = scan(&source, false);
    let plan = plan_sync(
        &ipod,
        &lib.albums,
        &scan(&ipod, true),
        FREE,
        &SyncOptions {
            unplayable: Some(Unplayable::Convert),
            ..options()
        },
    );
    assert!(!plan.needs_decision && plan.copy_count == 0);
    assert!(!plan.affected[0].convertible);
    assert!(
        plan.albums[0].skipped[0]
            .reason
            .contains("PodSync cannot convert WavPack files."),
        "{:?}",
        plan.albums[0].skipped
    );
    // Without a choice the warning still comes (it lists the song as one that cannot be converted).
    let ask = plan_sync(&ipod, &lib.albums, &scan(&ipod, true), FREE, &options());
    assert!(ask.needs_decision);
}

#[test]
fn save_battery_also_converts_what_would_play_but_drain_the_battery() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("Music");
    let hires = wav(
        &source.join("A/01 Hi.wav"),
        96_000,
        24,
        2,
        &sine(96_000, 24, 2, 0.5, &[1000.0]),
    );
    tag(
        &hires,
        Tags {
            title: "Hi",
            artist: "X",
            album: Some("A"),
            track: 1,
            ..Default::default()
        },
    );
    let ipod = fake_ipod(dir.path());
    let lib = scan(&source, false);
    let normal = plan_sync(&ipod, &lib.albums, &scan(&ipod, true), FREE, &options());
    assert_eq!(
        (
            normal.convert_count,
            normal.copy_count,
            normal.needs_decision
        ),
        (0, 1, false)
    );
    let battery = plan_sync(
        &ipod,
        &lib.albums,
        &scan(&ipod, true),
        FREE,
        &SyncOptions {
            convert_mode: Mode::SaveBattery,
            ..options()
        },
    );
    assert_eq!(
        (battery.convert_count, battery.needs_decision),
        (1, false),
        "playable: no question"
    );
    let (report, _, _) = run(&battery, &dir.path().join("backups"));
    assert_eq!(report.converted, 1);
    let out = read_track(&ipod.join("Music/A/01 Hi.flac")).unwrap();
    assert_eq!((out.sample_rate, out.bit_depth), (Some(48_000), Some(16)));
}

#[test]
fn missing_extensions_are_reported_in_the_plan() {
    let dir = tempfile::tempdir().unwrap();
    let source = dookie(dir.path());
    let ipod = fake_ipod(dir.path());
    let lib = scan(&source, false);
    let fine = plan_sync(
        &ipod,
        &lib.albums,
        &scan(&ipod, true),
        FREE,
        &SyncOptions {
            unplayable: Some(Unplayable::Convert),
            ..options()
        },
    );
    assert!(fine.missing_extensions.is_empty());
    std::fs::remove_file(ipod.join("Reprise/Extensions/flac.rvx")).unwrap();
    let plan = plan_sync(
        &ipod,
        &lib.albums,
        &scan(&ipod, true),
        FREE,
        &SyncOptions {
            unplayable: Some(Unplayable::Convert),
            ..options()
        },
    );
    assert_eq!(plan.missing_extensions.len(), 1);
    assert_eq!(
        (
            plan.missing_extensions[0].id.as_str(),
            plan.missing_extensions[0].name.as_str(),
            plan.missing_extensions[0].songs
        ),
        ("flac", "FLAC", 3)
    );
    assert!(
        plan.warnings
            .iter()
            .any(|w| w.starts_with("The FLAC extension is not installed on the iPod: 3 songs")),
        "{:?}",
        plan.warnings
    );
}

fn soundtrack(dir: &Path) -> PathBuf {
    let source = dir.join("Music/PUKEY GODDESS SHOT TRICK");
    let names = [
        "001_DEMON'S_SHOT",
        "002_BAD_TRICK",
        "003_GODDESS",
        "004_RISE",
        "005_NIGHT",
    ];
    for name in names {
        // No TRACKNUMBER tag at all.
        cd_flac(
            &source.join(format!("{name}.flac")),
            Tags {
                title: name,
                artist: "Studio",
                album: Some("PUKEY GODDESS SHOT TRICK Soundtrack"),
                track: 0,
                ..Default::default()
            },
        );
    }
    dir.join("Music")
}

#[test]
fn track_order_comes_from_the_file_names_in_the_copies_only() {
    let dir = tempfile::tempdir().unwrap();
    let source = soundtrack(dir.path());
    let ipod = fake_ipod(dir.path());
    let lib = scan(&source, false);
    let album = &lib.albums[0];
    assert!(matches!(album.order, Order::FromNames { .. }));
    assert!(album.issue(&IssueKind::TrackNumbers).is_some());
    let shown: Vec<_> = album
        .tracks
        .iter()
        .map(|t| (t.file_name.as_str(), t.name_track))
        .collect();
    assert_eq!(shown[0], ("001_DEMON'S_SHOT.flac", Some(1)));
    assert_eq!(shown[4], ("005_NIGHT.flac", Some(5)));

    let originals = snapshot(&source);
    let plan = plan_sync(&ipod, &lib.albums, &scan(&ipod, true), FREE, &options());
    let copy = &plan.albums[0].copies[0];
    assert_eq!(
        copy.tag_changes,
        vec!["Track number from file name: 001 → 1".to_string()]
    );
    assert_eq!(plan.tag_change_count, 5);
    let (report, _, _) = run(&plan, &dir.path().join("backups"));
    assert_eq!(
        (report.copied, report.tag_edits),
        (5, 5),
        "{:?}",
        report.failed
    );
    assert_eq!(snapshot(&source), originals, "the originals are untouched");
    let ipod_lib = scan(&ipod, true);
    let tracks: Vec<_> = ipod_lib.albums[0]
        .tracks
        .iter()
        .map(|t| (t.file_name.clone(), t.track))
        .collect();
    assert_eq!(tracks[0], ("001_DEMON'S_SHOT.flac".to_string(), Some(1)));
    assert_eq!(tracks[4], ("005_NIGHT.flac".to_string(), Some(5)));
    assert!(ipod_lib.albums[0].issue(&IssueKind::TrackNumbers).is_none());
    // The change has a backup, so it can be undone.
    let backup = podsync_core::tags::list_backups(&dir.path().join("backups"));
    assert_eq!(backup.len(), 1);
    podsync_core::tags::undo(&dir.path().join("backups"), &backup[0].id).unwrap();
    assert_eq!(
        scan(&ipod, true).albums[0].tracks[0].track,
        Some(0),
        "back to what the file had"
    );
}

#[test]
fn fixing_the_order_of_an_album_already_on_the_ipod() {
    let dir = tempfile::tempdir().unwrap();
    let ipod = fake_ipod(dir.path());
    let folder = ipod.join("Music/Soundtrack");
    for name in ["001_A", "002_B", "003_C"] {
        cd_flac(
            &folder.join(format!("{name}.flac")),
            Tags {
                title: name,
                artist: "S",
                album: Some("Soundtrack"),
                ..Default::default()
            },
        );
    }
    let lib = scan(&ipod, true);
    let album = &lib.albums[0];
    let checks = run_checks(&ipod, &lib, None);
    let check = checks.iter().find(|c| c.id == "track-numbers").unwrap();
    assert_eq!(check.fix.as_ref().unwrap().action, "fix-track-order");
    let changes = album.order.changes(&album.tracks);
    assert_eq!(changes.len(), 3);
    let edits: Vec<_> = changes.iter().map(|n| (n.path.clone(), n.edit())).collect();
    podsync_core::tags::apply_with_backup(&edits, &dir.path().join("backups"), "Track numbers")
        .unwrap();
    let after = scan(&ipod, true);
    assert_eq!(
        after.albums[0]
            .tracks
            .iter()
            .map(|t| t.track)
            .collect::<Vec<_>>(),
        vec![Some(1), Some(2), Some(3)]
    );
    let checks = run_checks(&ipod, &after, None);
    assert_eq!(
        checks.iter().find(|c| c.id == "track-numbers").unwrap().fix,
        None
    );
}

fn four_songs(dir: &Path) -> PathBuf {
    let source = dir.join("Music");
    for n in 1..=4u32 {
        cd_flac(
            &source.join(format!("Album/{n:02} Song {n}.flac")),
            Tags {
                title: &format!("Song {n}"),
                artist: "A",
                album: Some("Album"),
                album_artist: Some("A"),
                track: n,
                ..Default::default()
            },
        );
    }
    source
}

#[test]
fn part_of_an_album_now_and_the_rest_later_without_doubles() {
    let dir = tempfile::tempdir().unwrap();
    let source = four_songs(dir.path());
    let ipod = fake_ipod(dir.path());
    let lib = scan(&source, false);
    let album = &lib.albums[0];
    let pick = |names: &[&str]| -> Vec<PathBuf> {
        album
            .tracks
            .iter()
            .filter(|t| names.iter().any(|n| t.file_name.starts_with(n)))
            .map(|t| t.path.clone())
            .collect()
    };

    let mut chosen = options();
    chosen.songs.insert(album.id.clone(), pick(&["02", "04"]));
    let plan = plan_sync(&ipod, &lib.albums, &scan(&ipod, true), FREE, &chosen);
    assert_eq!(plan.copy_count, 2);
    assert_eq!(
        plan.albums[0]
            .copies
            .iter()
            .map(|c| c.rel.as_str())
            .collect::<Vec<_>>(),
        vec!["/Music/Album/02 Song 2.flac", "/Music/Album/04 Song 4.flac"]
    );
    run(&plan, &dir.path().join("backups"));

    // Now the album shows as partly on the iPod.
    let ipod_lib = scan(&ipod, true);
    let mut albums = lib.albums.clone();
    mark_on_ipod(&mut albums, &ipod_lib);
    assert_eq!(
        (
            albums[0].status.clone(),
            albums[0].on_ipod,
            albums[0].tracks.len()
        ),
        (AlbumStatus::Partial, 2, 4)
    );
    assert_eq!(
        albums[0]
            .tracks
            .iter()
            .map(|t| t.on_ipod)
            .collect::<Vec<_>>(),
        vec![false, true, false, true]
    );
    assert_eq!(
        albums[0].ipod_folder.as_deref(),
        Some("Album"),
        "the rest goes into the same folder"
    );

    // The whole album again: only the two missing songs are copied, into the same folder.
    let plan = plan_sync(&ipod, &albums, &ipod_lib, FREE, &options());
    assert_eq!(plan.copy_count, 2);
    assert_eq!(plan.albums[0].folder, "Album");
    assert!(!plan.albums[0].new_folder);
    assert_eq!(
        plan.albums[0]
            .skipped
            .iter()
            .filter(|s| s.reason.starts_with("Already on the iPod"))
            .count(),
        2
    );
    run(&plan, &dir.path().join("backups"));
    let done = scan(&ipod, true);
    assert_eq!(done.albums.len(), 1);
    assert_eq!(done.albums[0].tracks.len(), 4);
    let names: Vec<_> = done.albums[0]
        .tracks
        .iter()
        .map(|t| t.file_name.clone())
        .collect();
    assert_eq!(
        names,
        vec![
            "01 Song 1.flac",
            "02 Song 2.flac",
            "03 Song 3.flac",
            "04 Song 4.flac"
        ]
    );

    // Choosing songs that are already there adds nothing.
    let mut albums = lib.albums.clone();
    mark_on_ipod(&mut albums, &done);
    assert_eq!(albums[0].status, AlbumStatus::OnIpod);
    let mut again = options();
    again
        .songs
        .insert(albums[0].id.clone(), pick(&["02", "03"]));
    let plan = plan_sync(&ipod, &albums, &done, FREE, &again);
    assert_eq!((plan.copy_count, plan.skip_count), (0, 2));
}

#[test]
fn songs_already_on_the_ipod_can_be_converted_or_removed_after_confirmation() {
    let dir = tempfile::tempdir().unwrap();
    let ipod = fake_ipod(dir.path());
    let folder = ipod.join("Music/Dookie");
    for (n, title) in [(1, "Burnout"), (2, "Having a Blast")] {
        let p = wav(
            &folder.join(format!("{n:02} {title}.wav")),
            192_000,
            24,
            2,
            &sine(192_000, 24, 2, 0.5, &[440.0]),
        );
        tag(&p, tags(title, n));
    }
    // A 192 kHz FLAC (silence: flacenc itself stops at 96 kHz).
    std::fs::write(folder.join("03 Big.flac"), silent_flac(192_000, 24, 2, 40)).unwrap();
    tag(&folder.join("03 Big.flac"), tags("Big", 3));
    let lib = scan(&ipod, true);
    assert_eq!(unplayable_on_ipod(&lib).len(), 3);
    let checks = run_checks(&ipod, &lib, None);
    let check = checks.iter().find(|c| c.id == "unplayable").unwrap();
    assert_eq!(check.status, podsync_core::checks::CheckStatus::Warning);
    assert!(
        check.fix.as_ref().unwrap().confirm.is_some(),
        "replacing needs a confirmation"
    );
    assert_eq!(check.more_fixes[0].action, "remove-unplayable");
    assert!(check.more_fixes[0].confirm.is_some());
    assert!(
        check.items[0].contains("/Music/Dookie/01 Burnout.wav (WAV · 24-bit · 192 kHz)"),
        "{:?}",
        check.items
    );

    let items = plan_convert_on_ipod(&ipod, &lib, Mode::Unplayable);
    assert_eq!(items.len(), 3);
    let mut seen = Vec::new();
    let (done, errors, cancelled) = convert_on_ipod(
        &items,
        &AtomicBool::new(false),
        &mut |_| {},
        &mut |n, c, _| seen.push((n, c)),
    );
    assert_eq!((done, errors.len(), cancelled), (3, 0, false), "{errors:?}");
    assert!(seen.contains(&(3, 3)));
    let after = scan(&ipod, true);
    let names: Vec<_> = after.albums[0]
        .tracks
        .iter()
        .map(|t| t.file_name.clone())
        .collect();
    assert_eq!(
        names,
        vec!["01 Burnout.flac", "02 Having a Blast.flac", "03 Big.flac"]
    );
    assert!(unplayable_on_ipod(&after).is_empty());
    assert_eq!(after.albums[0].tracks[2].sample_rate, Some(96_000));
    assert_eq!(after.albums[0].tracks[0].title.as_deref(), Some("Burnout"));
    assert!(std::fs::read_dir(&folder).unwrap().all(|e| {
        let n = e.unwrap().file_name().to_string_lossy().into_owned();
        !n.contains("part") && !n.contains("old")
    }));
}

#[test]
fn removing_unplayable_songs_stays_inside_music() {
    let dir = tempfile::tempdir().unwrap();
    let ipod = fake_ipod(dir.path());
    let p = wav(
        &ipod.join("Music/Dookie/01 Burnout.wav"),
        192_000,
        24,
        2,
        &sine(192_000, 24, 2, 0.2, &[440.0]),
    );
    tag(&p, tags("Burnout", 1));
    let outside = dir.path().join("outside.wav");
    std::fs::write(&outside, b"x").unwrap();
    let lib = scan(&ipod, true);
    let paths: Vec<PathBuf> = unplayable_on_ipod(&lib)
        .iter()
        .map(|t| t.path.clone())
        .collect();
    let (removed, errors) = remove_tracks(&ipod, &[paths.clone(), vec![outside.clone()]].concat());
    assert_eq!(removed, 1);
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(outside.exists());
    assert!(!p.exists());
}
