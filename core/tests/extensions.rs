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
    let st = status(&root, &Simulation::default(), &|_| 0);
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
        check.summary.contains("Hi-Res WAV/AIFF (2 songs)"),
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
