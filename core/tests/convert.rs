//! Converting hi-res files for the iPod: 24-bit/192 kHz and 6-channel files become copies the
//! iPod can play, in pure Rust, and the originals stay as they were.

mod common;

use common::audio::{flac, sine, wav};
use common::*;
use podsync_core::convert::{
    can_convert, convert_file, decode_all, is_fixable, spec_for, ConvertError, Mode,
};
use podsync_core::media::{read_track, TrackProblem};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

fn tags<'a>() -> Tags<'a> {
    Tags {
        title: "Basket Case",
        artist: "Green Day",
        album: Some("Dookie"),
        track: 7,
        ..Default::default()
    }
}

fn run(
    source: &Path,
    dest: &Path,
    mode: Mode,
) -> Result<podsync_core::convert::Converted, ConvertError> {
    let track = read_track(source).unwrap();
    let spec = spec_for(&track, mode).expect("needs a conversion");
    convert_file(source, dest, &spec, &AtomicBool::new(false), &mut |_| {})
}

#[test]
fn a_24_bit_192_khz_wav_becomes_24_bit_96_khz_flac() {
    let dir = tempfile::tempdir().unwrap();
    let source = wav(
        &dir.path().join("a/07 Basket Case.wav"),
        192_000,
        24,
        2,
        &sine(192_000, 24, 2, 1.5, &[1000.0, 440.0]),
    );
    tag(&source, tags());
    let before = snapshot(dir.path());
    let track = read_track(&source).unwrap();
    assert!(track
        .codec_problems
        .contains(&TrackProblem::SampleRateTooHigh { max: 96_000 }));
    assert!(is_fixable(&track) && can_convert(&track));
    let spec = spec_for(&track, Mode::Unplayable).unwrap();
    assert_eq!((spec.rate, spec.bits, spec.channels), (96_000, 24, 2));
    assert_eq!(
        spec.description,
        "converted: 24-bit/192 kHz → 24-bit/96 kHz"
    );

    let dest = dir.path().join("out/07 Basket Case.flac");
    let done = run(&source, &dest, Mode::Unplayable).unwrap();
    assert_eq!((done.frames_in, done.frames_out), (288_000, 144_000));
    assert_eq!(
        snapshot(dir.path())
            .into_iter()
            .filter(|(k, _)| !k.starts_with("out/"))
            .collect::<Vec<_>>(),
        before.into_iter().collect::<Vec<_>>(),
        "the original is untouched"
    );

    let out = read_track(&dest).unwrap();
    assert_eq!(
        (
            out.format.as_str(),
            out.sample_rate,
            out.bit_depth,
            out.channels
        ),
        ("FLAC", Some(96_000), Some(24), Some(2))
    );
    assert!(
        out.codec_problems.is_empty() || out.codec_problems == [TrackProblem::Converted],
        "{:?}",
        out.codec_problems
    );
    assert!(
        out.duration_ms.abs_diff(1500) <= 3,
        "{} ms",
        out.duration_ms
    );
    assert_eq!(
        (
            out.title.as_deref(),
            out.artist.as_deref(),
            out.album.as_deref(),
            out.track
        ),
        (
            Some("Basket Case"),
            Some("Green Day"),
            Some("Dookie"),
            Some(7)
        )
    );

    // The audio is the same tone: left 1 kHz, right 440 Hz, half scale.
    let (rate, channels, samples) = decode_all(&dest).unwrap();
    assert_eq!((rate, channels), (96_000, 2));
    let mid = samples.len() / 4..samples.len() * 3 / 4;
    let peak = |c: usize| {
        samples[mid.clone()]
            .iter()
            .skip(c)
            .step_by(2)
            .fold(0.0f64, |m, v| m.max(v.abs()))
    };
    assert!((peak(0) - 0.5).abs() < 0.003 && (peak(1) - 0.5).abs() < 0.003);
    assert!(!dir.path().join("out").read_dir().unwrap().any(|e| e
        .unwrap()
        .file_name()
        .to_string_lossy()
        .contains("part")));
}

#[test]
fn a_six_channel_file_becomes_a_stereo_downmix() {
    let dir = tempfile::tempdir().unwrap();
    // 5.1 at 48 kHz / 24-bit: only the front left channel carries sound.
    let source = wav(
        &dir.path().join("surround.wav"),
        48_000,
        24,
        6,
        &sine(48_000, 24, 6, 1.0, &[1000.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    );
    tag(&source, tags());
    let track = read_track(&source).unwrap();
    assert!(track
        .codec_problems
        .contains(&TrackProblem::TooManyChannels));
    let spec = spec_for(&track, Mode::Unplayable).unwrap();
    assert_eq!(
        (spec.rate, spec.bits, spec.channels, spec.downmix),
        (48_000, 24, 2, true)
    );
    assert!(
        spec.description.ends_with(", 6 channels → stereo"),
        "{}",
        spec.description
    );
    let dest = dir.path().join("surround.flac");
    run(&source, &dest, Mode::Unplayable).unwrap();
    let (rate, channels, samples) = decode_all(&dest).unwrap();
    assert_eq!((rate, channels), (48_000, 2));
    let left = samples
        .iter()
        .step_by(2)
        .fold(0.0f64, |m, v| m.max(v.abs()));
    let right = samples
        .iter()
        .skip(1)
        .step_by(2)
        .fold(0.0f64, |m, v| m.max(v.abs()));
    assert!(left > 0.15 && right < 1e-6, "left {left} right {right}");
    let out = read_track(&dest).unwrap();
    assert_eq!(out.channels, Some(2));
    assert_eq!(out.title.as_deref(), Some("Basket Case"));
}

#[test]
fn save_battery_brings_hi_res_down_to_16_bit_with_dither() {
    let dir = tempfile::tempdir().unwrap();
    // 24-bit/96 kHz FLAC with 4096-sample blocks: playable, but the iPod would convert it.
    let source = flac(
        &dir.path().join("hires.flac"),
        96_000,
        24,
        2,
        &sine(96_000, 24, 2, 1.0, &[1000.0]),
        4096,
    );
    let track = read_track(&source).unwrap();
    assert_eq!(track.codec_problems, vec![TrackProblem::Converted]);
    assert!(
        spec_for(&track, Mode::Unplayable).is_none(),
        "playable: nothing to do"
    );
    let spec = spec_for(&track, Mode::SaveBattery).unwrap();
    assert_eq!((spec.rate, spec.bits), (48_000, 16));
    assert_eq!(spec.description, "converted: 24-bit/96 kHz → 16-bit/48 kHz");
    let dest = dir.path().join("battery.flac");
    run(&source, &dest, Mode::SaveBattery).unwrap();
    let out = read_track(&dest).unwrap();
    assert_eq!((out.sample_rate, out.bit_depth), (Some(48_000), Some(16)));
    assert!(out.codec_problems.is_empty());
    // Dither adds noise of about one step of 16 bits to a tone that is otherwise clean.
    let (_, _, samples) = decode_all(&dest).unwrap();
    let step = 1.0 / 32768.0;
    let ideal = |n: usize| 0.5 * (2.0 * std::f64::consts::PI * 1000.0 * n as f64 / 48_000.0).sin();
    let worst = samples
        .chunks(2)
        .enumerate()
        .skip(2000)
        .take(40_000)
        .map(|(n, f)| (f[0] - ideal(n)).abs())
        .fold(0.0f64, f64::max);
    assert!(worst < 3.5 * step, "worst error {worst}");
    assert!(
        worst > 0.2 * step,
        "TPDF dither should leave some noise, got {worst}"
    );
}

#[test]
fn cd_quality_and_other_formats_need_no_conversion() {
    let dir = tempfile::tempdir().unwrap();
    let cd = cd_flac(&dir.path().join("cd.flac"), tags());
    assert!(spec_for(&read_track(&cd).unwrap(), Mode::SaveBattery).is_none());
    // WavPack and Opus cannot be decoded without another program, so they are never converted.
    let wv = common::formats::wavpack(&dir.path().join("a.wv"), tags(), 192_000, 24, 5);
    let track = read_track(&wv).unwrap();
    assert!(track.codec_problems.iter().any(|p| p.skips()));
    assert!(
        !can_convert(&track) && !is_fixable(&track) && spec_for(&track, Mode::Unplayable).is_none()
    );
    let opus = common::formats::opus(&dir.path().join("a.opus"), tags(), 6);
    assert!(spec_for(&read_track(&opus).unwrap(), Mode::SaveBattery).is_none());
}

#[test]
fn flac_with_oversized_blocks_is_re_encoded_at_the_same_quality() {
    let dir = tempfile::tempdir().unwrap();
    let source = flac(
        &dir.path().join("big.flac"),
        44_100,
        16,
        2,
        &sine(44_100, 16, 2, 1.0, &[500.0]),
        20000,
    );
    let track = read_track(&source).unwrap();
    assert!(
        matches!(
            track.codec_problems.first(),
            Some(TrackProblem::Unplayable { .. })
        ),
        "{:?}",
        track.codec_problems
    );
    let spec = spec_for(&track, Mode::Unplayable).unwrap();
    assert_eq!((spec.rate, spec.bits, spec.channels), (44_100, 16, 2));
    let dest = dir.path().join("fixed.flac");
    run(&source, &dest, Mode::Unplayable).unwrap();
    let out = read_track(&dest).unwrap();
    assert!(out.codec_problems.is_empty(), "{:?}", out.codec_problems);
    // Same audio, bit for bit (no resampling, no dither at the same depth).
    let a = decode_all(&source).unwrap();
    let b = decode_all(&dest).unwrap();
    assert_eq!(a, b);
}

#[test]
fn cancelling_leaves_nothing_behind() {
    let dir = tempfile::tempdir().unwrap();
    let source = wav(
        &dir.path().join("a.wav"),
        192_000,
        24,
        2,
        &sine(192_000, 24, 2, 3.0, &[1000.0]),
    );
    let track = read_track(&source).unwrap();
    let spec = spec_for(&track, Mode::Unplayable).unwrap();
    let dest = dir.path().join("a.flac");
    let cancel = AtomicBool::new(false);
    let mut calls = 0;
    let result = convert_file(&source, &dest, &spec, &cancel, &mut |_| {
        calls += 1;
        if calls == 3 {
            cancel.store(true, Ordering::Relaxed);
        }
    });
    assert_eq!(result, Err(ConvertError::Cancelled));
    assert!(!dest.exists());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn a_broken_file_fails_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    let source = wav(
        &dir.path().join("a.wav"),
        192_000,
        24,
        2,
        &sine(192_000, 24, 2, 1.0, &[1000.0]),
    );
    let track = read_track(&source).unwrap();
    let spec = spec_for(&track, Mode::Unplayable).unwrap();
    // Cut the file in the middle of the audio data; the header still promises the full length.
    let bytes = std::fs::read(&source).unwrap();
    std::fs::write(&source, &bytes[..bytes.len() / 2]).unwrap();
    let dest = dir.path().join("a.flac");
    let result = convert_file(&source, &dest, &spec, &AtomicBool::new(false), &mut |_| {});
    // A short file may convert (to the shorter length) or fail; either way no half file remains
    // unless it verified.
    match result {
        Ok(done) => assert!(done.frames_in < 192_000),
        Err(_) => assert!(!dest.exists()),
    }
}
