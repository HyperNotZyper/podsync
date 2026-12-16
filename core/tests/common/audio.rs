//! Real audio for the conversion tests: sine waves in WAV and FLAC files that decode.

use flacenc::component::BitRepr;
use flacenc::error::Verify;
use std::path::{Path, PathBuf};

/// `seconds` of audio: channel `c` carries a sine of `freqs[c % freqs.len()]` Hz at half scale;
/// a frequency of 0 makes that channel silent. Interleaved integers of `bits` bits.
pub fn sine(rate: u32, bits: u8, channels: u8, seconds: f64, freqs: &[f64]) -> Vec<i32> {
    let frames = (rate as f64 * seconds) as usize;
    let scale = (1i64 << (bits - 1)) as f64 - 1.0;
    let mut out = Vec::with_capacity(frames * channels as usize);
    for n in 0..frames {
        for c in 0..channels as usize {
            let f = freqs[c % freqs.len()];
            let v = if f == 0.0 {
                0.0
            } else {
                0.5 * (2.0 * std::f64::consts::PI * f * n as f64 / rate as f64).sin()
            };
            out.push((v * scale).round() as i32);
        }
    }
    out
}

/// A PCM WAV file (WAVE_FORMAT_EXTENSIBLE above two channels).
pub fn wav(path: &Path, rate: u32, bits: u8, channels: u8, samples: &[i32]) -> PathBuf {
    let width = bits as usize / 8;
    let data_len = samples.len() * width;
    let extensible = channels > 2;
    let fmt_len = if extensible { 40 } else { 16 };
    let mut b = b"RIFF".to_vec();
    b.extend(((4 + 8 + fmt_len + 8 + data_len) as u32).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend((fmt_len as u32).to_le_bytes());
    b.extend((if extensible { 0xFFFEu16 } else { 1 }).to_le_bytes());
    b.extend((channels as u16).to_le_bytes());
    b.extend(rate.to_le_bytes());
    b.extend((rate * channels as u32 * width as u32).to_le_bytes());
    b.extend((channels as u16 * width as u16).to_le_bytes());
    b.extend((bits as u16).to_le_bytes());
    if extensible {
        b.extend(22u16.to_le_bytes());
        b.extend((bits as u16).to_le_bytes());
        b.extend(0u32.to_le_bytes()); // channel mask
        b.extend([
            1, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71,
        ]); // PCM
    }
    b.extend(b"data");
    b.extend((data_len as u32).to_le_bytes());
    for s in samples {
        b.extend(&s.to_le_bytes()[..width]);
    }
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, b).unwrap();
    path.to_path_buf()
}

/// A FLAC file of real audio, made with flacenc.
pub fn flac(
    path: &Path,
    rate: u32,
    bits: u8,
    channels: u8,
    samples: &[i32],
    block: usize,
) -> PathBuf {
    let config = flacenc::config::Encoder::default().into_verified().unwrap();
    let source = flacenc::source::MemSource::from_samples(
        samples,
        channels as usize,
        bits as usize,
        rate as usize,
    );
    let mut stream = flacenc::encode_with_fixed_block_size(&config, source, block).unwrap();
    stream
        .stream_info_mut()
        .set_block_sizes(block, block)
        .unwrap();
    let mut sink = flacenc::bitsink::ByteSink::new();
    stream.write(&mut sink).unwrap();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, sink.as_slice()).unwrap();
    path.to_path_buf()
}
