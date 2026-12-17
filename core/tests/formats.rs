//! The formats beyond FLAC, MP3 and M4A: Opus, Vorbis, WavPack, WAV and AIFF. What each needs
//! on the iPod, the warnings of its format extension, and its cover, which Folder Sync only
//! takes from a cover file.

mod common;

use common::formats::{aiff, opus, vorbis, wav, wavpack};
use common::*;
use lofty::picture::PictureType;
use podsync_core::cache::ScanCache;
use podsync_core::checks::{run_checks, CheckStatus};
use podsync_core::cover::inspect_jpeg;
use podsync_core::fixes::{plan_missing_covers, write_covers};
use podsync_core::library::{mark_on_ipod, scan_ipod, scan_source, IssueKind, Library, Severity};
use podsync_core::media::{read_track, TrackProblem};
use podsync_core::plan::{plan_sync, SyncOptions};
use podsync_core::sync::execute;
use std::path::Path;
use std::sync::atomic::AtomicBool;

const FREE: u64 = 10 * 1024 * 1024 * 1024;

fn tags<'a>(title: &'a str, album: &'a str) -> Tags<'a> {
    Tags {
        title,
        artist: "Artist",
        album: Some(album),
        album_artist: Some("Artist"),
        track: 1,
        ..Default::default()
    }
}

fn with_cover<'a>(title: &'a str, album: &'a str, picture: Vec<u8>) -> Tags<'a> {
    Tags {
        pictures: vec![(PictureType::CoverFront, picture)],
        ..tags(title, album)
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

fn problems(path: &Path) -> Vec<TrackProblem> {
    read_track(path).unwrap().codec_problems
}

#[test]
fn reads_every_format_and_what_plays_it() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    let cases = [
        (
            opus(&d.join("a.opus"), tags("A", "X"), 2),
            "Opus",
            Some("opus"),
            48_000,
            2,
        ),
        (
            opus(&d.join("a.ogg"), tags("A", "X"), 1),
            "Opus",
            Some("opus"),
            48_000,
            1,
        ),
        (
            vorbis(&d.join("b.oga"), tags("B", "X"), 44_100, 2),
            "Vorbis",
            Some("vorbis"),
            44_100,
            2,
        ),
        (
            wavpack(&d.join("c.wv"), tags("C", "X"), 44_100, 16, 5),
            "WavPack",
            Some("wavpack"),
            44_100,
            2,
        ),
        (
            wav(&d.join("d.wav"), tags("D", "X"), 44_100, 16, 2, false),
            "WAV",
            None,
            44_100,
            2,
        ),
        (
            wav(&d.join("e.wav"), tags("E", "X"), 96_000, 24, 2, false),
            "WAV",
            Some("hires-wav"),
            96_000,
            2,
        ),
        (
            aiff(&d.join("f.aiff"), tags("F", "X"), 44_100, 16, None),
            "AIFF",
            Some("hires-wav"),
            44_100,
            2,
        ),
        (
            aiff(&d.join("g.aifc"), tags("G", "X"), 48_000, 16, Some(b"sowt")),
            "AIFF",
            Some("hires-wav"),
            48_000,
            2,
        ),
        (
            cd_flac(&d.join("h.flac"), tags("H", "X")),
            "FLAC",
            Some("flac"),
            44_100,
            2,
        ),
    ];
    for (path, format, needs, rate, channels) in cases {
        let t = read_track(&path).unwrap();
        let name = path.display();
        assert_eq!(t.format, format, "{name}");
        assert_eq!(t.needs.as_deref(), needs, "{name}");
        assert_eq!(t.sample_rate, Some(rate), "{name}");
        assert_eq!(t.channels, Some(channels), "{name}");
        assert_eq!(
            t.album.as_deref(),
            Some("X"),
            "{name}: tags written and read back"
        );
    }
}

#[test]
fn warnings_follow_each_format_extension() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    // Opus: more than two channels is skipped.
    assert_eq!(
        problems(&opus(&d.join("6ch.opus"), tags("A", "X"), 6)),
        [TrackProblem::TooManyChannels]
    );
    // Vorbis: up to 48 kHz.
    assert_eq!(
        problems(&vorbis(&d.join("96k.ogg"), tags("A", "X"), 96_000, 2)),
        [TrackProblem::SampleRateTooHigh { max: 48_000 }]
    );
    assert!(problems(&vorbis(&d.join("48k.ogg"), tags("A", "X"), 48_000, 2)).is_empty());
    // WavPack: the mode decides above 16 bits and above 48 kHz.
    assert_eq!(
        problems(&wavpack(&d.join("n96.wv"), tags("A", "X"), 96_000, 24, 5)),
        [TrackProblem::Converted]
    );
    assert!(problems(&wavpack(&d.join("h96.wv"), tags("A", "X"), 96_000, 24, 10))[0].skips());
    assert!(problems(&wavpack(&d.join("vh48.wv"), tags("A", "X"), 48_000, 24, 16))[0].skips());
    assert!(problems(&wavpack(&d.join("vh16.wv"), tags("A", "X"), 44_100, 16, 16)).is_empty());
    assert_eq!(
        problems(&wavpack(&d.join("192.wv"), tags("A", "X"), 192_000, 16, 2)),
        [TrackProblem::SampleRateTooHigh { max: 96_000 }]
    );
    // WAV and AIFF: Hi-Res WAV/AIFF converts above 16 bits and 48 kHz, skips above 96 kHz.
    assert_eq!(
        problems(&wav(
            &d.join("24.wav"),
            tags("A", "X"),
            48_000,
            24,
            2,
            false
        )),
        [TrackProblem::Converted]
    );
    assert_eq!(
        problems(&wav(
            &d.join("192.wav"),
            tags("A", "X"),
            192_000,
            16,
            2,
            false
        )),
        [TrackProblem::SampleRateTooHigh { max: 96_000 }]
    );
    assert_eq!(
        problems(&wav(
            &d.join("6ch.wav"),
            tags("A", "X"),
            48_000,
            16,
            6,
            false
        )),
        [TrackProblem::TooManyChannels]
    );
    let ext = read_track(&wav(
        &d.join("ext.wav"),
        tags("A", "X"),
        44_100,
        16,
        2,
        true,
    ))
    .unwrap();
    assert_eq!(
        ext.needs.as_deref(),
        Some("hires-wav"),
        "Apple's player skips WAVE_FORMAT_EXTENSIBLE"
    );
    assert!(ext.codec_problems.is_empty());
    assert_eq!(
        problems(&aiff(&d.join("24.aiff"), tags("A", "X"), 96_000, 24, None)),
        [TrackProblem::Converted]
    );
    // FLAC: above 96 kHz is skipped, above 48 kHz converted.
    assert_eq!(
        problems(&flac(&d.join("192.flac"), tags("A", "X"), 192_000, 24)),
        [TrackProblem::SampleRateTooHigh { max: 96_000 }]
    );
    assert_eq!(
        problems(&flac(&d.join("96.flac"), tags("A", "X"), 96_000, 24)),
        [TrackProblem::Converted]
    );

    // The warnings reach the album, and a skipped file is not copied.
    let source = d.join("lib");
    wavpack(&source.join("Hi/1.wv"), tags("1", "Hi"), 96_000, 24, 10);
    wavpack(&source.join("Hi/2.wv"), tags("2", "Hi"), 96_000, 24, 5);
    let lib = scan(&source, false);
    let album = &lib.albums[0];
    let unplayable = album.issue(&IssueKind::Unplayable).unwrap();
    assert_eq!(unplayable.severity, Severity::Warning);
    assert!(
        unplayable.message.contains("high or very high mode"),
        "{}",
        unplayable.message
    );
    assert_eq!(
        album.issue(&IssueKind::Converted).unwrap().severity,
        Severity::Notice
    );
    let root = fake_ipod(d);
    let plan = plan_sync(
        &root,
        &lib.albums,
        &scan(&root, true),
        FREE,
        &SyncOptions::default(),
    );
    assert_eq!(plan.albums[0].copies.len(), 1);
    assert_eq!(plan.albums[0].skipped.len(), 1);
}

/// Opus and WavPack albums get a cover.jpg from their own art, even with covers off, as
/// Folder Sync shows no art from inside them; a FLAC album with covers off gets none.
#[test]
fn covers_come_out_of_opus_and_wavpack() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("lib");
    let art = png(800, 800, [200, 40, 40]);
    for n in 1..=2 {
        opus(
            &source.join(format!("Opus/{n}.opus")),
            with_cover(&format!("O{n}"), "Opus Album", art.clone()),
            2,
        );
        wavpack(
            &source.join(format!("Wv/{n}.wv")),
            with_cover(
                &format!("W{n}"),
                "WavPack Album",
                progressive_jpeg(1000, 1000),
            ),
            44_100,
            16,
            5,
        );
    }
    cd_flac(
        &source.join("Flac/1.flac"),
        with_cover("F1", "Flac Album", art.clone()),
    );
    // The art of a WavPack file is read back as it was written.
    let track = read_track(&source.join("Wv/1.wv")).unwrap();
    assert_eq!(track.pictures.len(), 1);
    assert!(track.pictures[0].front);

    let root = fake_ipod(dir.path());
    let mut lib = scan(&source, false);
    let ipod = scan(&root, true);
    mark_on_ipod(&mut lib.albums, &ipod);
    let options = SyncOptions {
        write_covers: false,
        ..Default::default()
    };
    let plan = plan_sync(&root, &lib.albums, &ipod, FREE, &options);
    let by_title = |t: &str| plan.albums.iter().find(|a| a.title == t).unwrap();
    for title in ["Opus Album", "WavPack Album"] {
        let album = by_title(title);
        assert!(album.cover.is_some(), "{title}: {:?}", album.notes);
        assert!(
            album
                .notes
                .iter()
                .any(|n| n.contains("although covers are off")),
            "{:?}",
            album.notes
        );
    }
    assert!(
        by_title("Flac Album").cover.is_none(),
        "Folder Sync reads FLAC art itself"
    );

    let report = execute(
        &plan,
        &dir.path().join("backups"),
        &AtomicBool::new(false),
        &mut |_| {},
        &mut |_| {},
    );
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert_eq!(report.covers, 2);
    for folder in ["Opus Album", "WavPack Album"] {
        let jpeg = std::fs::read(root.join("Music").join(folder).join("cover.jpg")).unwrap();
        let facts = inspect_jpeg(&jpeg).unwrap();
        assert!(facts.ipod_safe() && facts.is_420(), "{folder}: {facts:?}");
        assert_eq!((facts.width, facts.height), (320, 320));
    }
    assert!(!root.join("Music/Flac Album/cover.jpg").exists());

    // On the iPod they now count as albums with a cover, and Folder Sync's checks pass.
    let ipod = scan(&root, true);
    for album in ipod.albums.iter().filter(|a| a.title != "Flac Album") {
        assert!(
            album.issue(&IssueKind::NoCover).is_none(),
            "{}: {:?}",
            album.title,
            album.issues
        );
    }
}

#[test]
fn warns_when_an_opus_album_has_no_cover() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("lib");
    opus(&source.join("Bare/1.opus"), tags("1", "Bare"), 2);
    vorbis(&source.join("Bare/2.ogg"), tags("2", "Bare"), 44_100, 2);
    let lib = scan(&source, false);
    let issue = lib.albums[0].issue(&IssueKind::NoCover).unwrap();
    assert_eq!(issue.severity, Severity::Warning);
    assert!(
        issue.message.contains("Opus and Vorbis files"),
        "{}",
        issue.message
    );

    let root = fake_ipod(dir.path());
    let plan = plan_sync(
        &root,
        &lib.albums,
        &scan(&root, true),
        FREE,
        &SyncOptions::default(),
    );
    assert!(plan.albums[0].cover.is_none());
    assert!(
        plan.warnings
            .iter()
            .any(|w| w.contains("shows without a cover")),
        "{:?}",
        plan.warnings
    );
}

#[test]
fn another_file_of_the_folder_gives_the_cover() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("lib");
    opus(&source.join("Mixed/1.opus"), tags("1", "Mixed"), 2);
    wavpack(
        &source.join("Mixed/2.wv"),
        with_cover("2", "Mixed", png(400, 400, [0, 0, 255])),
        44_100,
        16,
        2,
    );
    let lib = scan(&source, false);
    assert!(lib.albums[0].issue(&IssueKind::NoCover).is_none());
    let root = fake_ipod(dir.path());
    let plan = plan_sync(
        &root,
        &lib.albums,
        &scan(&root, true),
        FREE,
        &SyncOptions::default(),
    );
    let cover = plan.albums[0].cover.as_ref().unwrap();
    assert!(cover.description.contains("2.wv"), "{}", cover.description);
}

#[test]
fn makes_a_cover_for_an_opus_folder_on_the_ipod() {
    let dir = tempfile::tempdir().unwrap();
    let root = fake_ipod(dir.path());
    std::fs::write(root.join("Reprise/Extensions/opus.rvx"), b"RVX").unwrap();
    opus(
        &root.join("Music/Live/1.opus"),
        with_cover("1", "Live", png(500, 500, [0, 200, 0])),
        2,
    );
    let ipod = scan(&root, true);
    let issue = ipod.albums[0].issue(&IssueKind::NoCover).unwrap();
    assert_eq!(issue.severity, Severity::Warning);
    let checks = run_checks(&root, &ipod, None);
    let covers = checks.iter().find(|c| c.id == "covers").unwrap();
    assert_eq!(covers.items, ["/Music/Live: no cover for Opus files"]);
    let (done, errors) = write_covers(&plan_missing_covers(&ipod));
    assert_eq!((done, errors.len()), (1, 0));
    let facts = inspect_jpeg(&std::fs::read(root.join("Music/Live/cover.jpg")).unwrap()).unwrap();
    assert!(facts.ipod_safe());
}

#[test]
fn extension_check_follows_the_formats_in_the_music() {
    let dir = tempfile::tempdir().unwrap();
    let root = fake_ipod(dir.path());
    let ext = |source: Option<&Library>| {
        run_checks(&root, &scan(&root, true), source)
            .into_iter()
            .find(|c| c.id == "extensions")
            .unwrap()
    };
    // FLAC music with codec, flac and folder-sync installed: fine.
    cd_flac(&root.join("Music/F/1.flac"), tags("1", "F"));
    assert_eq!(ext(None).status, CheckStatus::Ok);

    // Opus on the iPod without opus.rvx: those songs stay at 0:00.
    opus(&root.join("Music/O/1.opus"), tags("1", "O"), 2);
    let check = ext(None);
    assert_eq!(check.status, CheckStatus::Warning);
    assert_eq!(check.summary, "Missing: Opus (1 song on this iPod).");
    assert!(
        check.items.contains(
            &"Opus: not found: the songs on this iPod stay at 0:00 (1 song on this iPod)"
                .to_string()
        ),
        "{:?}",
        check.items
    );
    assert!(check.detail.contains("RepriseOS Installer") && check.detail.contains("0:00"));
    assert!(check.fix.is_none(), "PodSync installs nothing");

    // WavPack and AIFF in the library count too; a stock WAV needs nothing.
    let source = dir.path().join("lib");
    wavpack(&source.join("W/1.wv"), tags("1", "W"), 44_100, 16, 2);
    aiff(&source.join("A/1.aiff"), tags("1", "A"), 44_100, 16, None);
    wav(
        &source.join("S/1.wav"),
        tags("1", "S"),
        44_100,
        16,
        2,
        false,
    );
    let lib = scan(&source, false);
    assert_eq!(
        ext(Some(&lib)).summary,
        "Missing: Opus (1 song on this iPod), WavPack (1 song in your music folder), Hi-Res WAV/AIFF (1 song in your music folder)."
    );
    for id in ["opus", "wavpack", "hires-wav"] {
        std::fs::write(root.join(format!("Reprise/Extensions/{id}.rvx")), b"RVX").unwrap();
    }
    assert_eq!(ext(Some(&lib)).status, CheckStatus::Ok);

    // Without Codec none of them plays.
    std::fs::remove_file(root.join("Reprise/Extensions/codec.rvx")).unwrap();
    let summary = ext(Some(&lib)).summary;
    assert!(
        summary.starts_with("Missing: Codec (") && summary.contains("cannot play without it"),
        "{summary}"
    );
}

#[test]
fn editing_a_wavpack_file_keeps_its_cover() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Wv/1.wv");
    wavpack(
        &path,
        with_cover("Old", "Wv", png(400, 400, [10, 20, 30])),
        44_100,
        16,
        2,
    );
    let before = read_track(&path).unwrap();
    let edit = podsync_core::tags::TagEdit {
        title: Some("New".into()),
        ..Default::default()
    };
    podsync_core::tags::write_edit(&path, &edit).unwrap();
    let after = read_track(&path).unwrap();
    assert_eq!(after.title.as_deref(), Some("New"));
    assert_eq!(after.pictures, before.pictures);
    assert_eq!(after.pictures.len(), 1);
}
