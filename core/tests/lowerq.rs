//! "Lower quality to save battery": the profile, and rebuilding from the original.

mod common;

use common::audio::{flac, sine, wav};
use common::*;
use podsync_core::cache::ScanCache;
use podsync_core::convert::{decode_all, spec_for, Mode};
use podsync_core::library::{scan_ipod, scan_source};
use podsync_core::lowerq::{apply_lower_quality, plan_lower_quality};
use podsync_core::media::read_track;
use std::path::Path;
use std::sync::atomic::AtomicBool;

fn song(path: &Path, rate: u32, bits: u8, seconds: f64, tags: Tags) {
    if rate > 96_000 {
        // The test FLAC encoder stops at 96 kHz; a WAV can hold more.
        wav(path, rate, bits, 2, &sine(rate, bits, 2, seconds, &[440.0]));
        return tag_file(path, tags);
    }
    flac(
        path,
        rate,
        bits,
        2,
        &sine(rate, bits, 2, seconds, &[440.0]),
        4096,
    );
    tag_file(path, tags);
}

fn tag_file(path: &Path, tags: Tags) {
    tag(path, tags);
}

fn t<'a>(title: &'a str) -> Tags<'a> {
    Tags {
        title,
        artist: "Artist",
        album: Some("Album"),
        album_artist: Some("Artist"),
        track: 1,
        ..Default::default()
    }
}

#[test]
fn the_save_battery_profile_stays_in_the_sample_rate_family_and_goes_to_16_bit() {
    let dir = tempfile::tempdir().unwrap();
    for (rate, bits, want_rate, want_bits) in [
        (44_100, 24, 44_100, 16),
        (88_200, 24, 44_100, 16),
        (176_400, 24, 44_100, 16),
        (48_000, 24, 48_000, 16),
        (96_000, 24, 48_000, 16),
        (192_000, 24, 48_000, 16),
        (96_000, 16, 48_000, 16),
    ] {
        let ext = if rate > 96_000 { "wav" } else { "flac" };
        let path = dir.path().join(format!("{rate}-{bits}.{ext}"));
        song(&path, rate, bits, 0.1, t("x"));
        let track = read_track(&path).unwrap();
        let spec = spec_for(&track, Mode::SaveBattery)
            .unwrap_or_else(|| panic!("{rate}/{bits} needs a conversion"));
        assert_eq!(
            (spec.rate, spec.bits, spec.channels),
            (want_rate, want_bits, 2),
            "{rate}/{bits}"
        );
    }
    // Already light: nothing to do.
    let path = dir.path().join("light.flac");
    song(&path, 44_100, 16, 0.1, t("x"));
    assert!(spec_for(&read_track(&path).unwrap(), Mode::SaveBattery).is_none());
    // "Make it playable" only goes as far as the iPod needs: 24-bit/192 kHz → 24-bit/96 kHz.
    let path = dir.path().join("big.wav");
    song(&path, 192_000, 24, 0.1, t("x"));
    let spec = spec_for(&read_track(&path).unwrap(), Mode::Unplayable).unwrap();
    assert_eq!((spec.rate, spec.bits), (96_000, 24));
}

#[test]
fn lowering_the_quality_rebuilds_from_the_original_and_keeps_ipod_tags() {
    let dir = tempfile::tempdir().unwrap();
    let ipod = fake_ipod(dir.path());
    let lib = dir.path().join("music");
    let original = lib.join("Album/01 Song.flac");
    song(&original, 96_000, 24, 0.6, t("Song"));
    // The iPod holds an earlier, poorer copy (44.1 kHz): a rebuild from it could not give 48 kHz.
    let copy = ipod.join("Music/Album/01 Song.flac");
    song(
        &copy,
        44_100,
        24,
        0.6,
        Tags {
            album_artist: Some("Merged Artist"),
            ..t("Song")
        },
    );
    let original_hash = snapshot(&lib);

    let source = scan_source(&lib, &mut ScanCache::default(), &mut |_| {});
    let on_ipod = scan_ipod(&ipod, &mut ScanCache::default(), &mut |_| {});
    let tracks: Vec<_> = on_ipod.albums[0].tracks.iter().collect();

    let plan = plan_lower_quality(&ipod, "Album", &tracks, &source);
    assert_eq!(plan.subject, "Song", "one song: its title");
    assert_eq!(plan.items.len(), 1, "{plan:?}");
    assert!(
        plan.items[0].line.contains("16-bit/48 kHz")
            && plan.items[0].line.contains("from 24-bit/96 kHz")
            && plan.items[0].line.contains("dither"),
        "{}",
        plan.items[0].line
    );
    assert!(plan.summary.contains("afterwards"));
    assert_eq!(snapshot(&ipod).len(), snapshot(&ipod).len());
    let before = snapshot(&ipod);

    let mut log = Vec::new();
    let report = apply_lower_quality(
        &ipod,
        &plan,
        &tracks,
        &AtomicBool::new(false),
        &mut |l| log.push(l),
        &mut |_, _, _| {},
    );
    assert_eq!((report.done, report.cancelled), (1, false), "{report:?}");
    assert_ne!(snapshot(&ipod), before);

    let after = read_track(&copy).unwrap();
    assert_eq!(
        (after.sample_rate, after.bit_depth),
        (Some(48_000), Some(16))
    );
    assert_eq!(
        after.album_artist.as_deref(),
        Some("Merged Artist"),
        "tag changes made on the iPod survive"
    );
    let (rate, channels, samples) = decode_all(&copy).unwrap();
    assert_eq!((rate, channels), (48_000, 2));
    assert!(samples.len() > 48_000, "about 0.6 s of audio");
    assert_eq!(
        snapshot(&lib),
        original_hash,
        "the original is never touched"
    );
    assert!(
        log.iter()
            .any(|l| l.contains("Lowering the quality") && l.contains("\"Song\"")),
        "{log:?}"
    );
}

#[test]
fn a_song_without_an_original_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let ipod = fake_ipod(dir.path());
    let lib = dir.path().join("music");
    std::fs::create_dir_all(&lib).unwrap();
    song(
        &ipod.join("Music/Album/01 Lost.flac"),
        96_000,
        24,
        0.3,
        t("Lost"),
    );
    let source = scan_source(&lib, &mut ScanCache::default(), &mut |_| {});
    let on_ipod = scan_ipod(&ipod, &mut ScanCache::default(), &mut |_| {});
    let tracks: Vec<_> = on_ipod.albums[0].tracks.iter().collect();
    let plan = plan_lower_quality(&ipod, "Album", &tracks, &source);
    assert!(plan.items.is_empty());
    assert_eq!(plan.no_original, vec!["01 Lost.flac"]);
    let before = snapshot(&ipod);
    let report = apply_lower_quality(
        &ipod,
        &plan,
        &tracks,
        &AtomicBool::new(false),
        &mut |_| {},
        &mut |_, _, _| {},
    );
    assert_eq!(report.done, 0);
    assert_eq!(
        snapshot(&ipod),
        before,
        "nothing is built from the iPod copy"
    );
}
