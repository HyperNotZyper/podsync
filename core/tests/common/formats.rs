//! Short silent files of the other formats Folder Sync imports, built by hand: Ogg Opus,
//! Ogg Vorbis, WavPack, WAV and AIFF. Only the headers are real; nothing here decodes them.

use super::{tag, Tags};
use std::path::{Path, PathBuf};

/// The Ogg CRC: polynomial 0x04C11DB7, no reflection, starting at 0.
fn ogg_crc(data: &[u8]) -> u32 {
    let mut crc = 0u32;
    for byte in data {
        crc ^= (*byte as u32) << 24;
        for _ in 0..8 {
            crc = if crc & 0x8000_0000 != 0 {
                crc << 1 ^ 0x04c1_1db7
            } else {
                crc << 1
            };
        }
    }
    crc
}

/// One Ogg page holding whole packets.
fn ogg_page(packets: &[Vec<u8>], granule: u64, sequence: u32, flags: u8) -> Vec<u8> {
    let mut lacing = Vec::new();
    for packet in packets {
        lacing.extend(std::iter::repeat_n(255u8, packet.len() / 255));
        lacing.push((packet.len() % 255) as u8);
    }
    let mut page = b"OggS\0".to_vec();
    page.push(flags);
    page.extend(granule.to_le_bytes());
    page.extend(0x5059_4e43u32.to_le_bytes()); // serial
    page.extend(sequence.to_le_bytes());
    page.extend([0; 4]);
    page.push(lacing.len() as u8);
    page.extend(lacing);
    for packet in packets {
        page.extend(packet);
    }
    let crc = ogg_crc(&page);
    page[22..26].copy_from_slice(&crc.to_le_bytes());
    page
}

fn write(path: &Path, bytes: Vec<u8>) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// One second of Ogg Opus silence: 50 empty 20 ms packets.
pub fn opus(path: &Path, tags: Tags, channels: u8) -> PathBuf {
    let mut head = b"OpusHead\x01".to_vec();
    head.push(channels);
    head.extend(312u16.to_le_bytes());
    head.extend(48_000u32.to_le_bytes());
    head.extend(0i16.to_le_bytes());
    if channels > 2 {
        // Mapping family 1: one stream per channel, none coupled.
        head.extend([1, channels, 0]);
        head.extend(0..channels);
    } else {
        head.push(0);
    }
    let mut comments = b"OpusTags".to_vec();
    comments.extend(7u32.to_le_bytes());
    comments.extend(b"PodSync");
    comments.extend(0u32.to_le_bytes());
    let toc = if channels == 1 { 0xf8 } else { 0xfc };
    let audio: Vec<Vec<u8>> = (0..50).map(|_| vec![toc]).collect();
    let mut bytes = ogg_page(&[head], 0, 0, 0x02);
    bytes.extend(ogg_page(&[comments], 0, 1, 0));
    bytes.extend(ogg_page(&audio, 312 + 48_000, 2, 0x04));
    write(path, bytes);
    tag(path, tags)
}

/// Ogg Vorbis headers and one page of packets that stand in for audio.
pub fn vorbis(path: &Path, tags: Tags, rate: u32, channels: u8) -> PathBuf {
    let mut ident = b"\x01vorbis".to_vec();
    ident.extend(0u32.to_le_bytes());
    ident.push(channels);
    ident.extend(rate.to_le_bytes());
    ident.extend(0i32.to_le_bytes());
    ident.extend(128_000i32.to_le_bytes());
    ident.extend(0i32.to_le_bytes());
    ident.extend([0xb8, 0x01]);
    let mut comments = b"\x03vorbis".to_vec();
    comments.extend(7u32.to_le_bytes());
    comments.extend(b"PodSync");
    comments.extend(0u32.to_le_bytes());
    comments.push(1);
    let setup = b"\x05vorbis\x00\x42\x43\x56\x01".to_vec();
    let audio: Vec<Vec<u8>> = (0..20).map(|_| vec![0u8; 8]).collect();
    let mut bytes = ogg_page(&[ident], 0, 0, 0x02);
    bytes.extend(ogg_page(&[comments, setup], 0, 1, 0));
    bytes.extend(ogg_page(&audio, rate as u64, 2, 0x04));
    write(path, bytes);
    tag(path, tags)
}

/// A WavPack file of one block. `terms` is the number of decorrelation terms the encoder
/// mode uses: 2 fast, 5 normal, 10 high, 16 very high.
pub fn wavpack(path: &Path, tags: Tags, rate: u32, bits: u8, terms: u8) -> PathBuf {
    const RATES: [u32; 15] = [
        6000, 8000, 9600, 11025, 12000, 16000, 22050, 24000, 32000, 44100, 48000, 64000, 88200,
        96000, 192000,
    ];
    let index = RATES
        .iter()
        .position(|r| *r == rate)
        .expect("a standard rate") as u32;
    let flags = (bits as u32 / 8 - 1) | 0x800 | 0x1000 | index << 23;
    let mut items = Vec::new();
    // ID_DECORR_TERMS, one byte a term, padded to an even length.
    let padded = terms as usize + (terms as usize & 1);
    items.push(0x02 | if terms & 1 == 1 { 0x40 } else { 0 });
    items.push((padded / 2) as u8);
    items.extend((0..terms).map(|t| 17 + t % 2));
    items.resize(items.len() + padded - terms as usize, 0);
    // ID_WV_BITSTREAM: four bytes that stand in for audio.
    items.extend([0x0a, 2, 0, 0, 0, 0]);
    let samples = rate;
    let mut block = b"wvpk".to_vec();
    block.extend(((24 + items.len()) as u32).to_le_bytes());
    block.extend(0x410u16.to_le_bytes());
    block.extend([0, 0]);
    block.extend(samples.to_le_bytes()); // total samples
    block.extend(0u32.to_le_bytes()); // block index
    block.extend(samples.to_le_bytes()); // block samples
    block.extend(flags.to_le_bytes());
    block.extend(0u32.to_le_bytes()); // crc
    block.extend(items);
    write(path, block);
    tag(path, tags)
}

/// One second of WAV silence. `extensible` writes WAVE_FORMAT_EXTENSIBLE.
pub fn wav(
    path: &Path,
    tags: Tags,
    rate: u32,
    bits: u8,
    channels: u16,
    extensible: bool,
) -> PathBuf {
    let align = channels * (bits as u16).div_ceil(8);
    let mut fmt = Vec::new();
    fmt.extend(if extensible { 0xfffeu16 } else { 1 }.to_le_bytes());
    fmt.extend(channels.to_le_bytes());
    fmt.extend(rate.to_le_bytes());
    fmt.extend((rate * align as u32).to_le_bytes());
    fmt.extend(align.to_le_bytes());
    fmt.extend((bits as u16).to_le_bytes());
    if extensible {
        fmt.extend(22u16.to_le_bytes());
        fmt.extend((bits as u16).to_le_bytes());
        fmt.extend(3u32.to_le_bytes());
        fmt.extend([
            1, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71,
        ]);
    }
    let data = vec![0u8; (rate * align as u32) as usize];
    let mut bytes = b"RIFF".to_vec();
    bytes.extend(((4 + 8 + fmt.len() + 8 + data.len()) as u32).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend((fmt.len() as u32).to_le_bytes());
    bytes.extend(fmt);
    bytes.extend(b"data");
    bytes.extend((data.len() as u32).to_le_bytes());
    bytes.extend(data);
    write(path, bytes);
    tag(path, tags)
}

/// The 80-bit IEEE extended form of a whole number, as AIFF writes its rate.
fn extended(value: u32) -> [u8; 10] {
    let shift = value.leading_zeros();
    let exponent = 16383 + 31 - shift;
    let mantissa = (value as u64) << (32 + shift);
    let mut out = [0; 10];
    out[..2].copy_from_slice(&(exponent as u16).to_be_bytes());
    out[2..].copy_from_slice(&mantissa.to_be_bytes());
    out
}

/// One second of AIFF silence; `compression` makes it AIFF-C of that type.
pub fn aiff(
    path: &Path,
    tags: Tags,
    rate: u32,
    bits: u8,
    compression: Option<&[u8; 4]>,
) -> PathBuf {
    let channels = 2u16;
    let frames = rate;
    let mut comm = Vec::new();
    comm.extend(channels.to_be_bytes());
    comm.extend(frames.to_be_bytes());
    comm.extend((bits as u16).to_be_bytes());
    comm.extend(extended(rate));
    if let Some(kind) = compression {
        comm.extend(kind);
        comm.extend([0, 0]);
    }
    let data = vec![0u8; (frames * channels as u32 * (bits as u32).div_ceil(8)) as usize];
    let mut body = if compression.is_some() {
        b"AIFCFVER\0\0\0\x04\xa2\x80\x51\x40".to_vec()
    } else {
        b"AIFF".to_vec()
    };
    body.extend(b"COMM");
    body.extend((comm.len() as u32).to_be_bytes());
    body.extend(comm);
    body.extend(b"SSND");
    body.extend(((8 + data.len()) as u32).to_be_bytes());
    body.extend([0; 8]);
    body.extend(data);
    let mut bytes = b"FORM".to_vec();
    bytes.extend((body.len() as u32).to_be_bytes());
    bytes.extend(body);
    write(path, bytes);
    tag(path, tags)
}
