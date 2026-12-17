mod common;

use common::*;
use lofty::picture::PictureType;
use podsync_core::cache::ScanCache;
use podsync_core::cover::inspect_jpeg;
use podsync_core::library::{scan_ipod, scan_source, IssueKind};
use podsync_core::media::{embedded_picture, read_track};
use podsync_core::tags::{apply_with_backup, list_backups, merge_edits, undo};

#[test]
fn reads_tags_quality_and_pictures() {
    let dir = tempfile::tempdir().unwrap();
    let path = flac(
        &dir.path().join("a.flac"),
        Tags {
            title: "Song",
            artist: "Artist",
            album: Some("Album"),
            compilation: true,
            track: 7,
            pictures: vec![(PictureType::CoverFront, png(10, 10, [0, 0, 255]))],
            ..Default::default()
        },
        96_000,
        24,
    );
    let t = read_track(&path).unwrap();
    assert_eq!(t.format, "FLAC");
    assert_eq!(t.title.as_deref(), Some("Song"));
    assert_eq!(t.track, Some(7));
    assert!(t.compilation);
    assert_eq!(
        (t.sample_rate, t.bit_depth, t.channels),
        (Some(96_000), Some(24), Some(2))
    );
    assert_eq!(t.pictures.len(), 1);
    assert!(t.pictures[0].front);
}

#[test]
fn extracts_the_front_cover_over_other_pictures() {
    let dir = tempfile::tempdir().unwrap();
    let back = png(30, 30, [0, 255, 0]);
    let front = progressive_jpeg(900, 700);
    let path = cd_flac(
        &dir.path().join("a.flac"),
        Tags {
            title: "S",
            artist: "A",
            album: Some("B"),
            pictures: vec![
                (PictureType::CoverBack, back),
                (PictureType::CoverFront, front.clone()),
            ],
            ..Default::default()
        },
    );
    assert_eq!(embedded_picture(&path).unwrap().unwrap(), front);
    let out = podsync_core::cover::to_ipod_jpeg(&front).unwrap();
    let facts = inspect_jpeg(&out).unwrap();
    assert!(facts.baseline && facts.is_420());
    assert_eq!(
        (facts.width, facts.height),
        (320, 320),
        "cropped to a square"
    );
}

fn track(dir: &std::path::Path, name: &str, album: &str, aa: Option<&str>, comp: bool, n: u32) {
    cd_flac(
        &dir.join(name),
        Tags {
            title: name,
            artist: "Jamiroquai",
            album: Some(album),
            album_artist: aa,
            compilation: comp,
            track: n,
            ..Default::default()
        },
    );
}

#[test]
fn detects_albums_the_ipod_would_split() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src/High Times");
    track(&src, "1.flac", "High Times", Some("Jamiroquai"), false, 1);
    track(&src, "2.flac", "High Times", None, true, 2);
    track(&src, "3.flac", "High Times", Some("Jamiroquai"), false, 3);
    let lib = scan_source(
        &dir.path().join("src"),
        &mut ScanCache::default(),
        &mut |_| {},
    );
    // One album (one folder), flagged as split.
    assert_eq!(
        lib.albums.len(),
        1,
        "{:?}",
        lib.albums.iter().map(|a| &a.title).collect::<Vec<_>>()
    );
    let split = lib.albums[0]
        .issue(&IssueKind::Split)
        .expect("split warning");
    assert!(split.message.contains("2 albums"));

    // The same on the iPod, folder by folder.
    let ipod = fake_ipod(dir.path());
    let folder = ipod.join("Music/High Times");
    track(
        &folder,
        "1.flac",
        "High Times",
        Some("Jamiroquai"),
        false,
        1,
    );
    track(&folder, "2.flac", "High Times", Some("Jamiroquai"), true, 2);
    let lib = scan_ipod(&ipod, &mut ScanCache::default(), &mut |_| {});
    assert!(lib.albums[0].issue(&IssueKind::Split).is_some());
}

#[test]
fn consistent_albums_are_not_split() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    track(
        &src.join("CD1"),
        "1.flac",
        "Live",
        Some("Jamiroquai"),
        false,
        1,
    );
    track(
        &src.join("CD2"),
        "2.flac",
        "Live",
        Some("Jamiroquai"),
        false,
        1,
    );
    // Same title, different album artist: a different album.
    cd_flac(
        &src.join("Other/x.flac"),
        Tags {
            title: "X",
            artist: "Queen",
            album: Some("Live"),
            album_artist: Some("Queen"),
            ..Default::default()
        },
    );
    let lib = scan_source(&src, &mut ScanCache::default(), &mut |_| {});
    assert_eq!(lib.albums.len(), 2);
    let j = lib
        .albums
        .iter()
        .find(|a| a.artist == "Jamiroquai")
        .unwrap();
    assert_eq!(j.tracks.len(), 2);
    assert!(j.issue(&IssueKind::Split).is_none());
}

#[test]
fn warns_about_mixed_embedded_covers() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("Hits");
    for (n, color) in [(1, [255, 0, 0]), (2, [0, 255, 0])] {
        cd_flac(
            &src.join(format!("{n}.flac")),
            Tags {
                title: "T",
                artist: &format!("Artist {n}"),
                album: Some("Hits"),
                compilation: true,
                track: n,
                pictures: vec![(PictureType::CoverFront, png(20, 20, color))],
                ..Default::default()
            },
        );
    }
    let lib = scan_source(&src, &mut ScanCache::default(), &mut |_| {});
    assert_eq!(lib.albums.len(), 1);
    assert_eq!(lib.albums[0].artist, "Various Artists");
    assert!(lib.albums[0].issue(&IssueKind::MixedCovers).is_some());
    assert!(lib.albums[0].issue(&IssueKind::Split).is_none());
}

#[test]
fn merge_then_undo_restores_the_original_tags() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    let cover = png(40, 40, [9, 9, 9]);
    let a = cd_flac(
        &src.join("1.flac"),
        Tags {
            title: "One",
            artist: "Jamiroquai",
            album: Some("High Times"),
            album_artist: Some("Jamiroquai"),
            pictures: vec![(PictureType::CoverFront, cover.clone())],
            ..Default::default()
        },
    );
    let b = cd_flac(
        &src.join("2.flac"),
        Tags {
            title: "Two",
            artist: "Jamiroquai",
            album: Some("High Times: Singles"),
            compilation: true,
            ..Default::default()
        },
    );
    let backups = dir.path().join("backups");
    let edits = merge_edits(&[a.clone(), b.clone()], "High Times", "Jamiroquai");
    let backup = apply_with_backup(&edits, &backups, "Merge into one album").unwrap();
    assert!(backups.join(format!("{}.json", backup.id)).is_file());
    for p in [&a, &b] {
        let t = read_track(p).unwrap();
        assert_eq!(t.album.as_deref(), Some("High Times"));
        assert_eq!(t.album_artist.as_deref(), Some("Jamiroquai"));
        assert!(!t.compilation);
    }
    // The cover and the other tags survive the rewrite.
    assert_eq!(embedded_picture(&a).unwrap().unwrap(), cover);
    assert_eq!(read_track(&b).unwrap().title.as_deref(), Some("Two"));
    let lib = scan_source(&src, &mut ScanCache::default(), &mut |_| {});
    assert_eq!(lib.albums.len(), 1);
    assert!(lib.albums[0].issue(&IssueKind::Split).is_none());

    assert_eq!(list_backups(&backups).len(), 1);
    undo(&backups, &backup.id).unwrap();
    let tb = read_track(&b).unwrap();
    assert_eq!(tb.album.as_deref(), Some("High Times: Singles"));
    assert_eq!(tb.album_artist, None);
    assert!(tb.compilation);
    assert!(list_backups(&backups)[0].undone);
    assert!(undo(&backups, &backup.id).is_err(), "undo twice");
}

#[test]
fn second_scan_comes_from_the_cache() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    for n in 1..=4 {
        cd_flac(
            &src.join(format!("{n}.flac")),
            Tags {
                title: "T",
                artist: "A",
                album: Some("B"),
                track: n,
                ..Default::default()
            },
        );
    }
    let file = dir.path().join("cache.json");
    let mut cache = ScanCache::load(&file);
    let first = scan_source(&src, &mut cache, &mut |_| {});
    assert_eq!(first.cached, 0);
    cache.save(&file).unwrap();
    let mut cache = ScanCache::load(&file);
    let second = scan_source(&src, &mut cache, &mut |_| {});
    assert_eq!(second.cached, 4);
    assert_eq!(second.albums, first.albums);
}

/// Writing tags must leave the audio untouched, whatever block the file
/// ended with (lofty 0.22 damaged files that had no trailing PADDING).
#[test]
fn tag_writes_keep_the_audio_intact() {
    let dir = tempfile::tempdir().unwrap();
    let raw = silent_flac(44_100, 16, 2, 3);
    let (_, original_audio) = flac_layout(&raw);
    let path = dir.path().join("a.flac");
    std::fs::write(&path, &raw).unwrap(); // ends with VORBIS_COMMENT, no PADDING
    let edit = podsync_core::tags::TagEdit {
        album: Some("High Times".into()),
        compilation: Some(true),
        ..Default::default()
    };
    podsync_core::tags::write_edit(&path, &edit).unwrap();
    let (_, audio) = flac_layout(&std::fs::read(&path).unwrap());
    assert_eq!(audio, original_audio);
    // Again, now with a picture block in the file.
    let tagged = cd_flac(
        &dir.path().join("b.flac"),
        Tags {
            title: "T",
            artist: "A",
            pictures: vec![(PictureType::CoverFront, png(8, 8, [1, 2, 3]))],
            ..Default::default()
        },
    );
    podsync_core::tags::write_edit(&tagged, &edit).unwrap();
    let (types, audio) = flac_layout(&std::fs::read(&tagged).unwrap());
    assert_eq!(audio, original_audio);
    assert!(types.contains(&6), "picture kept: {types:?}");
}

#[test]
fn several_music_folders_are_one_library() {
    use podsync_core::library::scan_sources;
    let dir = tempfile::tempdir().unwrap();
    let (a, b, gone) = (
        dir.path().join("a"),
        dir.path().join("b"),
        dir.path().join("gone"),
    );
    std::fs::create_dir_all(a.join("Nested")).unwrap();
    std::fs::create_dir_all(&b).unwrap();
    track(&a, "1.flac", "First", None, false, 1);
    track(&a.join("Nested"), "1.flac", "Second", None, false, 1);
    track(&b, "1.flac", "Third", None, false, 1);
    let roots = vec![a.clone(), a.join("Nested"), b.clone(), gone.clone()];
    let lib = scan_sources(&roots, &mut ScanCache::default(), &mut |_| {});
    let mut titles: Vec<_> = lib.albums.iter().map(|x| x.title.clone()).collect();
    titles.sort();
    // The nested folder is part of "a" and is not read twice.
    assert_eq!(titles, ["First", "Second", "Third"]);
    assert_eq!(lib.track_count, 3);
    assert_eq!(lib.roots, vec![a, b]);
    assert_eq!(lib.missing, vec![gone]);
}
