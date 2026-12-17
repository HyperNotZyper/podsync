//! Extension rows and the warnings about music whose extension is missing.

mod common;

use common::audio::{sine, wav};
use common::*;
use podsync_core::cache::ScanCache;
use podsync_core::checks::{run_checks, CheckStatus};
use podsync_core::extensions::{status, Simulation, EXTENSIONS};
use podsync_core::library::{scan_ipod, Library};
use std::path::Path;

fn scan(path: &Path) -> Library {
    scan_ipod(path, &mut ScanCache::default(), &mut |_| {})
}

fn hires_wav(path: &Path) {
    // 24-bit/96 kHz stereo: Apple's player skips it; Hi-Res WAV/AIFF plays it.
    let samples = vec![0i32; 96_000 * 2];
    wav(path, 96_000, 24, 2, &samples);
}

#[test]
fn rows_cover_every_extension_with_installed_state() {
    let dir = tempfile::tempdir().unwrap();
    let root = fake_ipod(dir.path());
    let st = status(&root, &Simulation::default(), false, &|_| (0, 0));
    assert_eq!(st.rows.len(), EXTENSIONS.len());
    let installed: Vec<_> = st
        .rows
        .iter()
        .filter(|r| r.installed)
        .map(|r| r.id.as_str())
        .collect();
    assert_eq!(installed, ["folder-sync", "codec", "flac"]);
    let hires = st.rows.iter().find(|r| r.id == "hires-wav").unwrap();
    assert!(!hires.installed && !hires.simulated);
    assert!(hires.needed_for.contains(".wav"));
}

#[test]
fn hi_res_wav_without_its_extension_warns_with_count_and_name() {
    let dir = tempfile::tempdir().unwrap();
    let root = fake_ipod(dir.path());
    hires_wav(&root.join("Music/Live/1.wav"));
    hires_wav(&root.join("Music/Live/2.wav"));
    let check = run_checks(&root, &scan(&root), None)
        .into_iter()
        .find(|c| c.id == "extensions")
        .unwrap();
    assert_eq!(check.status, CheckStatus::Warning);
    assert!(
        check
            .summary
            .contains("Hi-Res WAV/AIFF (2 songs on this iPod)"),
        "{}",
        check.summary
    );
    assert!(
        check
            .items
            .iter()
            .any(|i| i.starts_with("Hi-Res WAV/AIFF: not found") && i.contains("2 songs")),
        "{:?}",
        check.items
    );
    assert!(check.detail.contains("repriseos.com") && check.fix.is_none());
}

#[test]
fn a_missing_codec_is_reported_when_format_extensions_are_installed() {
    let dir = tempfile::tempdir().unwrap();
    let root = fake_ipod(dir.path());
    std::fs::remove_file(root.join("Reprise/Extensions/codec.rvx")).unwrap();
    // No song needs it yet; FLAC is installed, so Codec is still reported.
    let check = run_checks(&root, &scan(&root), None)
        .into_iter()
        .find(|c| c.id == "extensions")
        .unwrap();
    assert_eq!(check.status, CheckStatus::Warning);
    assert!(
        check.summary.contains("Codec") && check.summary.contains("cannot play without it"),
        "{}",
        check.summary
    );
    let _ = sine;
}

#[test]
fn nothing_is_reported_when_everything_needed_is_installed() {
    let dir = tempfile::tempdir().unwrap();
    let root = fake_ipod(dir.path());
    cd_flac(
        &root.join("Music/F/1.flac"),
        Tags {
            title: "1",
            artist: "F",
            album: Some("F"),
            track: 1,
            ..Default::default()
        },
    );
    let check = run_checks(&root, &scan(&root), None)
        .into_iter()
        .find(|c| c.id == "extensions")
        .unwrap();
    assert_eq!(check.status, CheckStatus::Ok);
}

fn flac_album(root: &Path, count: usize) {
    for n in 1..=count {
        cd_flac(
            &root.join(format!("Music/Big/{n:03}.flac")),
            Tags {
                title: "Song",
                artist: "Big",
                album: Some("Big"),
                track: n as u32,
                ..Default::default()
            },
        );
    }
}

#[test]
fn songs_on_the_ipod_and_in_the_music_folder_are_counted_apart() {
    use podsync_core::checks::needed_extensions;
    let dir = tempfile::tempdir().unwrap();
    let ipod = fake_ipod(&dir.path().join("a"));
    hires_wav(&ipod.join("Music/Live/1.wav"));
    hires_wav(&ipod.join("Music/Live/2.wav"));
    let music = dir.path().join("music");
    flac_album(&music, 142);
    let ipod_lib = scan(&ipod);
    let source = podsync_core::library::scan_source(&music, &mut ScanCache::default(), &mut |_| {});

    let needed = needed_extensions(&ipod, Some(&ipod_lib), Some(&source));
    let get = |id: &str| {
        needed
            .iter()
            .find(|n| n.id == id)
            .map(|n| (n.on_ipod, n.in_music))
    };
    assert_eq!(get("hires-wav"), Some((2, 0)));
    assert_eq!(get("flac"), Some((0, 142)));
    assert_eq!(get("codec"), Some((2, 142)));

    // Another iPod (a "fake" one) shows its own numbers, never those of the first one.
    let other = fake_ipod(&dir.path().join("b"));
    let other_lib = scan(&other);
    let needed = needed_extensions(&other, Some(&other_lib), Some(&source));
    let get = |id: &str| {
        needed
            .iter()
            .find(|n| n.id == id)
            .map(|n| (n.on_ipod, n.in_music))
    };
    assert_eq!(get("hires-wav"), None);
    assert_eq!(get("flac"), Some((0, 142)));
    // No iPod library at all (not scanned yet): nothing on the iPod is claimed.
    let needed = needed_extensions(&other, None, Some(&source));
    assert!(needed.iter().all(|n| n.on_ipod == 0));
}

#[test]
fn missing_for_songs_on_the_ipod_warns_and_missing_only_for_the_music_folder_is_softer() {
    let dir = tempfile::tempdir().unwrap();
    let music = dir.path().join("music");
    flac_album(&music, 3);
    let source = podsync_core::library::scan_source(&music, &mut ScanCache::default(), &mut |_| {});

    // Only the music folder needs FLAC, and FLAC is not installed: a soft notice.
    let ipod = fake_ipod(&dir.path().join("a"));
    std::fs::remove_file(ipod.join("Reprise/Extensions/flac.rvx")).unwrap();
    let check = run_checks(&ipod, &scan(&ipod), Some(&source))
        .into_iter()
        .find(|c| c.id == "extensions")
        .unwrap();
    assert_eq!(check.status, CheckStatus::Info, "{}", check.summary);
    assert!(
        check.summary.contains("3 songs in your music folder")
            && check
                .summary
                .contains("would be a problem if you sync those songs"),
        "{}",
        check.summary
    );

    // Songs on the iPod need an extension that is missing: a real warning.
    let ipod = fake_ipod(&dir.path().join("b"));
    hires_wav(&ipod.join("Music/Live/1.wav"));
    let check = run_checks(&ipod, &scan(&ipod), Some(&source))
        .into_iter()
        .find(|c| c.id == "extensions")
        .unwrap();
    assert_eq!(check.status, CheckStatus::Warning);
    assert!(
        check
            .summary
            .contains("Hi-Res WAV/AIFF (1 song on this iPod)"),
        "{}",
        check.summary
    );
    assert!(
        check
            .items
            .iter()
            .any(|i| i.contains("the songs on this iPod stay at 0:00")),
        "{:?}",
        check.items
    );
}
