mod common;

use common::*;
use lofty::picture::PictureType;
use podsync_core::cache::ScanCache;
use podsync_core::cover::inspect_jpeg;
use podsync_core::library::{mark_on_ipod, scan_ipod, scan_source, AlbumStatus, Library};
use podsync_core::plan::{plan_sync, SyncOptions, SyncPlan};
use podsync_core::sync::{execute, verify, SyncReport};
use podsync_core::tags::TagEdit;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

const FREE: u64 = 10 * 1024 * 1024 * 1024;

struct Setup {
    _dir: tempfile::TempDir,
    source: PathBuf,
    ipod: PathBuf,
    backups: PathBuf,
}

/// Two albums: one with a large progressive front cover, one plain.
fn setup() -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("Tidal");
    let cover = progressive_jpeg(1000, 1000);
    for n in 1..=3 {
        cd_flac(
            &source.join(format!("Jamiroquai - High Times/{n:02} Song {n}.flac")),
            Tags {
                title: &format!("Song {n}"),
                artist: "Jamiroquai",
                album: Some("High Times"),
                album_artist: Some("Jamiroquai"),
                track: n,
                pictures: vec![
                    (PictureType::Other, png(50, 50, [255, 0, 0])),
                    (PictureType::CoverFront, cover.clone()),
                ],
                ..Default::default()
            },
        );
    }
    // A flat folder with a second album and its own cover.jpg.
    for n in 1..=2 {
        cd_flac(
            &source.join(format!("Flat/Daft Punk - {n}.flac")),
            Tags {
                title: &format!("Track {n}"),
                artist: "Daft Punk",
                album: Some("Discovery"),
                track: n,
                ..Default::default()
            },
        );
    }
    std::fs::write(source.join("Flat/cover.jpg"), progressive_jpeg(600, 600)).unwrap();
    let ipod = fake_ipod(dir.path());
    let backups = dir.path().join("backups");
    Setup {
        source,
        ipod,
        backups,
        _dir: dir,
    }
}

fn scan(path: &Path, ipod: bool) -> Library {
    let mut cache = ScanCache::default();
    if ipod {
        scan_ipod(path, &mut cache, &mut |_| {})
    } else {
        scan_source(path, &mut cache, &mut |_| {})
    }
}

fn plan(s: &Setup, options: &SyncOptions) -> SyncPlan {
    let mut source = scan(&s.source, false);
    let ipod = scan(&s.ipod, true);
    mark_on_ipod(&mut source.albums, &ipod);
    plan_sync(&s.ipod, &source.albums, &ipod, FREE, options)
}

fn run(s: &Setup, plan: &SyncPlan) -> SyncReport {
    execute(
        plan,
        &s.backups,
        &AtomicBool::new(false),
        &mut |_| {},
        &mut |_| {},
    )
}

fn covers_on() -> SyncOptions {
    SyncOptions {
        write_covers: true,
        ..Default::default()
    }
}

#[test]
fn preview_writes_nothing() {
    let s = setup();
    let before_ipod = snapshot(&s.ipod);
    let before_source = snapshot(&s.source);
    let p = plan(&s, &covers_on());
    assert_eq!(p.copy_count, 5);
    assert_eq!(p.cover_count, 2);
    assert!(p.enough_space);
    assert_eq!(snapshot(&s.ipod), before_ipod);
    assert_eq!(snapshot(&s.source), before_source);
}

#[test]
fn copies_into_one_folder_per_album_with_baseline_covers() {
    let s = setup();
    let report = run(&s, &plan(&s, &covers_on()));
    assert_eq!(report.copied, 5);
    assert_eq!(report.verified, 5);
    assert!(report.failed.is_empty() && report.mismatched.is_empty());
    assert_eq!(report.covers, 2);
    for folder in ["High Times", "Discovery"] {
        let dir = s.ipod.join("Music").join(folder);
        assert!(dir.is_dir(), "{folder}");
        let facts = inspect_jpeg(&std::fs::read(dir.join("cover.jpg")).unwrap()).unwrap();
        assert!(facts.baseline && !facts.progressive, "{folder}: {facts:?}");
        assert_eq!((facts.width, facts.height), (320, 320));
        assert!(facts.is_420() && !facts.exif && !facts.icc);
    }
    assert!(s.ipod.join("Music/High Times/01 Song 1.flac").is_file());
    assert!(s.ipod.join("Music/Discovery/Daft Punk - 2.flac").is_file());
    // Nothing was written outside /Music, and no temporary files remain.
    let tree = snapshot(&s.ipod);
    assert!(tree
        .keys()
        .all(|k| k.starts_with("Music/") || k.starts_with("Reprise/")));
    assert!(tree.keys().all(|k| !k.ends_with(".podsync-part")));
}

#[test]
fn second_sync_changes_nothing_and_albums_count_as_on_ipod() {
    let s = setup();
    run(&s, &plan(&s, &covers_on()));
    let first = snapshot(&s.ipod);
    let again = plan(&s, &covers_on());
    assert_eq!(again.copy_count, 0);
    assert_eq!(again.cover_count, 0);
    assert_eq!(again.skip_count, 5);
    let report = run(&s, &again);
    assert_eq!(report.copied, 0);
    assert_eq!(snapshot(&s.ipod), first);

    let mut source = scan(&s.source, false);
    mark_on_ipod(&mut source.albums, &scan(&s.ipod, true));
    assert!(source
        .albums
        .iter()
        .all(|a| a.status == AlbumStatus::OnIpod));
}

#[test]
fn never_overwrites_existing_files() {
    let s = setup();
    let dir = s.ipod.join("Music/High Times");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("01 Song 1.flac"), b"someone else's file").unwrap();
    std::fs::write(dir.join("cover.jpg"), b"my own cover").unwrap();
    let p = plan(&s, &covers_on());
    let report = run(&s, &p);
    assert_eq!(
        std::fs::read(dir.join("01 Song 1.flac")).unwrap(),
        b"someone else's file"
    );
    assert_eq!(
        std::fs::read(dir.join("cover.jpg")).unwrap(),
        b"my own cover"
    );
    assert!(report
        .skipped
        .iter()
        .any(|k| k.rel.as_deref() == Some("/Music/High Times/01 Song 1.flac")));
    assert_eq!(report.copied, 4);
}

#[test]
fn replaces_a_cover_only_when_asked() {
    let s = setup();
    let dir = s.ipod.join("Music/High Times");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("cover.jpg"), progressive_jpeg(800, 800)).unwrap();
    let options = SyncOptions {
        write_covers: true,
        overwrite_covers: true,
        ..Default::default()
    };
    let p = plan(&s, &options);
    assert!(p
        .albums
        .iter()
        .any(|a| a.cover.as_ref().is_some_and(|c| c.replaces)));
    run(&s, &p);
    let facts = inspect_jpeg(&std::fs::read(dir.join("cover.jpg")).unwrap()).unwrap();
    assert!(facts.ipod_safe());
}

#[test]
fn checksums_catch_a_damaged_copy() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.flac");
    std::fs::write(&file, silent_flac(44_100, 16, 2, 2)).unwrap();
    let (size, hash) = podsync_core::sync::sha256_file(&file).unwrap();
    assert_eq!(verify(&file, size, &hash), Ok(()));
    let mut bytes = std::fs::read(&file).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 0xFF;
    std::fs::write(&file, &bytes).unwrap();
    assert_eq!(
        verify(&file, size, &hash),
        Err("checksum differs from the source".into())
    );
    std::fs::write(&file, b"short").unwrap();
    assert!(verify(&file, size, &hash)
        .unwrap_err()
        .starts_with("size is 5 bytes"));
}

#[test]
fn cancel_stops_and_removes_the_partial_file() {
    let s = setup();
    let p = plan(&s, &covers_on());
    let cancel = AtomicBool::new(false);
    let report = execute(&p, &s.backups, &cancel, &mut |_| {}, &mut |progress| {
        if progress.index == 1 {
            cancel.store(true, Ordering::Relaxed);
        }
    });
    assert!(report.cancelled);
    assert_eq!(report.copied, 1);
    assert_eq!(report.covers, 0);
    let tree = snapshot(&s.ipod);
    assert!(
        tree.keys().all(|k| !k.ends_with(".podsync-part")),
        "{tree:?}"
    );
    assert_eq!(tree.keys().filter(|k| k.ends_with(".flac")).count(), 1);
}

#[test]
fn tag_edits_go_to_the_copy_only() {
    let s = setup();
    let source = scan(&s.source, false);
    let album = source
        .albums
        .iter()
        .find(|a| a.title == "Discovery")
        .unwrap();
    let mut options = covers_on();
    for t in &album.tracks {
        options.tag_edits.insert(
            t.path.clone(),
            TagEdit {
                album_artist: Some("Daft Punk".into()),
                ..Default::default()
            },
        );
    }
    let p = plan(&s, &options);
    assert_eq!(p.tag_change_count, 2);
    let report = run(&s, &p);
    assert_eq!(report.tag_edits, 2);
    assert!(report.tag_backup.is_some());
    let copy = podsync_core::media::read_track(&s.ipod.join("Music/Discovery/Daft Punk - 1.flac"))
        .unwrap();
    assert_eq!(copy.album_artist.as_deref(), Some("Daft Punk"));
    let original = podsync_core::media::read_track(&album.tracks[0].path).unwrap();
    assert_eq!(original.album_artist, None);
}

#[test]
fn same_title_other_artist_gets_its_own_folder() {
    let s = setup();
    let dir = s.ipod.join("Music/Discovery");
    cd_flac(
        &dir.join("x.flac"),
        Tags {
            title: "X",
            artist: "Someone Else",
            album: Some("Discovery"),
            track: 1,
            ..Default::default()
        },
    );
    let p = plan(&s, &covers_on());
    let discovery = p.albums.iter().find(|a| a.title == "Discovery").unwrap();
    assert_eq!(discovery.folder, "Discovery (Daft Punk)");
}

#[test]
fn not_enough_space_is_reported() {
    let s = setup();
    let mut source = scan(&s.source, false);
    let ipod = scan(&s.ipod, true);
    mark_on_ipod(&mut source.albums, &ipod);
    let p = plan_sync(&s.ipod, &source.albums, &ipod, 1024, &covers_on());
    assert!(!p.enough_space);
    assert!(p.warnings[0].starts_with("Not enough free space"));
}

#[test]
fn skips_files_the_ipod_cannot_play() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("src");
    flac(
        &source.join("hi.flac"),
        Tags {
            title: "Hi",
            artist: "A",
            album: Some("Hires"),
            track: 1,
            ..Default::default()
        },
        192_000,
        24,
    );
    flac(
        &source.join("ok.flac"),
        Tags {
            title: "Ok",
            artist: "A",
            album: Some("Hires"),
            track: 2,
            ..Default::default()
        },
        96_000,
        24,
    );
    let ipod = fake_ipod(dir.path());
    let lib = scan(&source, false);
    let p = plan_sync(
        &ipod,
        &lib.albums,
        &scan(&ipod, true),
        FREE,
        &SyncOptions::default(),
    );
    assert_eq!(p.copy_count, 1);
    assert_eq!(
        p.albums[0].skipped[0].reason,
        "Above 96 kHz: the iPod skips this file."
    );
}
