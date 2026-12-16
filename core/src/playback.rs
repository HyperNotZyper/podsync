//! What RepriseOS plays, format by format.
//!
//! Taken from github.com/RepriseOS/extensions (6e9d2a6): `folder-sync/audio_tags.h`
//! (`at_is_audio_ext`) and `folder-sync/libsync.c` (`embedded_cover`, the cover names), the
//! READMEs of `flac`, `opus`, `vorbis`, `wavpack` and `hires-wav`, and the checks in
//! `wavpack/main.c`, `wavpack/wv.c` and `hires-wav/wav.c` that refuse a file.

use crate::media::TrackProblem;
use lofty::file::FileType;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// File extensions Folder Sync imports from /Music (`at_is_audio_ext`).
pub const FOLDER_SYNC_EXTENSIONS: &[&str] = &[
    "opus", "ogg", "oga", "wv", "flac", "m4a", "m4b", "mp4", "mp3", "wav", "aiff", "aif", "aifc",
    "afc",
];

/// Extensions whose embedded cover Folder Sync reads (`embedded_cover`: FLAC, MP3, M4A, M4B).
/// For every other format the album folder needs a cover file.
pub const EMBEDDED_COVER_EXTENSIONS: &[&str] = &["flac", "mp3", "m4a", "m4b"];

/// The format extensions, by catalog id, and their names.
pub const FORMAT_EXTENSIONS: &[(&str, &str)] = &[
    ("flac", "FLAC"),
    ("opus", "Opus"),
    ("vorbis", "Vorbis"),
    ("wavpack", "WavPack"),
    ("hires-wav", "Hi-Res WAV/AIFF"),
];

/// The file's extension, lower case.
pub fn extension(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

/// Whether Folder Sync takes this file's embedded cover.
pub fn embedded_cover_read(path: &Path) -> bool {
    EMBEDDED_COVER_EXTENSIONS.contains(&extension(path).as_str())
}

/// What decides whether RepriseOS plays a file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Facts {
    pub kind: Kind,
    pub channels: u8,
    pub rate: u32,
    pub bits: u8,
    pub float: bool,
    /// FLAC: the largest block and frame STREAMINFO states (0: not stated).
    pub max_block: u32,
    pub max_frame: u32,
    /// WavPack: the decorrelation terms of the first block (5 normal, 10 high, 16 very high).
    pub terms: Option<u8>,
    /// WavPack: a first block that is not also the last of its frame (more than two channels).
    pub multichannel: bool,
    /// WAV: RIFF (not RIFX/RF64), not WAVE_FORMAT_EXTENSIBLE, format tag 1, bytes per sample.
    pub riff: bool,
    pub extensible: bool,
    pub wav_tag: u16,
    pub width: u8,
    /// AIFF-C: the compression type; None for plain AIFF.
    pub aiff_compression: Option<String>,
    /// Ogg: the logical streams that start the file (a video track adds one).
    pub streams: u8,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Other,
    Flac,
    Mp3,
    Mp4,
    Opus,
    Vorbis,
    Speex,
    WavPack,
    Wav,
    Aiff,
}

/// What a file needs on the iPod and what goes wrong with it there.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Playback {
    /// The format extension that plays it, by catalog id; None when Apple's player does.
    pub needs: Option<&'static str>,
    pub problems: Vec<TrackProblem>,
}

const CD_RATE: u32 = 48_000;
const MAX_RATE: u32 = 96_000;
const MIN_RATE: u32 = 8_000;

/// The common limits of the codec library's formats: up to two channels, 8 to 96 kHz, and
/// conversion above 48 kHz or 16 bits.
fn codec_limits(f: &Facts, max_rate: u32, out: &mut Vec<TrackProblem>) {
    if f.channels > 2 {
        out.push(TrackProblem::TooManyChannels);
    }
    if f.rate > max_rate {
        out.push(TrackProblem::SampleRateTooHigh { max: max_rate });
    } else if f.rate > 0 && f.rate < MIN_RATE {
        out.push(TrackProblem::SampleRateTooLow);
    }
}

fn converted(f: &Facts, out: &mut Vec<TrackProblem>) {
    if !out.iter().any(TrackProblem::skips) && (f.rate > CD_RATE || f.bits > 16 || f.float) {
        out.push(TrackProblem::Converted);
    }
}

/// The rules of the format extensions.
pub fn assess(f: &Facts) -> Playback {
    let mut problems = Vec::new();
    let needs = match f.kind {
        Kind::Flac => {
            codec_limits(f, MAX_RATE, &mut problems);
            if f.max_block > 16_384 {
                problems.push(TrackProblem::Unplayable {
                    reason: "FLAC blocks of more than 16,384 samples".into(),
                });
            } else if f.max_frame > 128 * 1024 {
                problems.push(TrackProblem::Unplayable {
                    reason: "FLAC frames above 128 KB".into(),
                });
            }
            converted(f, &mut problems);
            Some("flac")
        }
        Kind::Opus => {
            // Opus always decodes at 48 kHz; only the channels can refuse it.
            if f.channels > 2 {
                problems.push(TrackProblem::TooManyChannels);
            } else if f.streams > 1 {
                problems.push(TrackProblem::Unplayable {
                    reason: "more than one stream in the file, such as video".into(),
                });
            }
            Some("opus")
        }
        Kind::Vorbis => {
            codec_limits(f, CD_RATE, &mut problems);
            Some("vorbis")
        }
        Kind::Speex => {
            problems.push(TrackProblem::Unplayable {
                reason: "Ogg Speex, which no RepriseOS extension plays".into(),
            });
            None
        }
        Kind::WavPack => {
            if f.multichannel {
                problems.push(TrackProblem::TooManyChannels);
            }
            codec_limits(f, MAX_RATE, &mut problems);
            let terms = f.terms.unwrap_or(0);
            if !problems.iter().any(TrackProblem::skips) {
                if f.bits > 16 && terms > 10 {
                    problems.push(TrackProblem::Unplayable {
                        reason: "WavPack's very high mode above 16 bits".into(),
                    });
                } else if f.rate > CD_RATE && terms > 5 {
                    problems.push(TrackProblem::Unplayable {
                        reason: "WavPack's high or very high mode above 48 kHz".into(),
                    });
                }
            }
            converted(f, &mut problems);
            Some("wavpack")
        }
        Kind::Wav => {
            let stock = f.riff
                && !f.extensible
                && f.wav_tag == 1
                && f.width <= 2
                && f.channels <= 2
                && (MIN_RATE..=CD_RATE).contains(&f.rate);
            let readable = (f.wav_tag == 1 && (1..=4).contains(&f.width))
                || (f.wav_tag == 3 && (f.width == 4 || f.width == 8));
            if stock || !readable {
                // Apple's player takes it, as hires-wav hands it over.
                None
            } else {
                codec_limits(f, MAX_RATE, &mut problems);
                converted(f, &mut problems);
                Some("hires-wav")
            }
        }
        Kind::Aiff => {
            let ours = match f.aiff_compression.as_deref() {
                None => true,
                Some(t) => matches!(t, "NONE" | "sowt" | "fl32" | "FL32" | "fl64" | "FL64"),
            };
            if ours {
                codec_limits(f, MAX_RATE, &mut problems);
                converted(f, &mut problems);
                Some("hires-wav")
            } else {
                None
            }
        }
        Kind::Mp3 | Kind::Mp4 | Kind::Other => {
            if f.channels > 2 {
                problems.push(TrackProblem::TooManyChannels);
            }
            None
        }
    };
    Playback { needs, problems }
}

/// Reads the facts of a file, given what lofty found.
pub fn facts(path: &Path, file_type: FileType, channels: u8, rate: u32, bits: u8) -> Facts {
    let mut f = Facts {
        channels,
        rate,
        bits,
        ..Default::default()
    };
    f.kind = match file_type {
        FileType::Flac => Kind::Flac,
        FileType::Mpeg => Kind::Mp3,
        FileType::Mp4 => Kind::Mp4,
        FileType::Opus => Kind::Opus,
        FileType::Vorbis => Kind::Vorbis,
        FileType::Speex => Kind::Speex,
        FileType::WavPack => Kind::WavPack,
        FileType::Wav => Kind::Wav,
        FileType::Aiff => Kind::Aiff,
        _ => Kind::Other,
    };
    let Ok(mut file) = std::fs::File::open(crate::paths::long(path)) else {
        return f;
    };
    // The headers are read the way the extensions read them; lofty's values stay where
    // a header cannot be read.
    let _ = match f.kind {
        Kind::Flac => flac_streaminfo(&mut file, &mut f),
        Kind::WavPack => wavpack_first_block(&mut file, &mut f),
        Kind::Wav => wav_format(&mut file, &mut f),
        Kind::Aiff => aiff_common(&mut file, &mut f),
        Kind::Opus => ogg_streams(&mut file, &mut f),
        _ => Ok(()),
    };
    f
}

type Io = std::io::Result<()>;

/// Counts the Ogg pages that begin a stream before the first other page: all
/// streams of a file start there, so two or more means audio plus something else.
fn ogg_streams<R: Read>(r: &mut R, f: &mut Facts) -> Io {
    let mut count = 0u8;
    loop {
        let mut head = [0u8; 27];
        if r.read_exact(&mut head).is_err() {
            break;
        }
        if &head[..4] != b"OggS" {
            return Err(bad());
        }
        if head[5] & 0x02 == 0 {
            break;
        }
        count = count.saturating_add(1);
        let lacing = read_n(r, head[26] as usize)?;
        let body: u64 = lacing.iter().map(|&b| b as u64).sum();
        std::io::copy(&mut r.by_ref().take(body), &mut std::io::sink())?;
    }
    f.streams = count;
    Ok(())
}

fn bad() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, "unexpected header")
}

fn read_n<R: Read>(r: &mut R, n: usize) -> std::io::Result<Vec<u8>> {
    let mut buf = vec![0; n];
    r.read_exact(&mut buf)?;
    Ok(buf)
}

fn be(b: &[u8]) -> u32 {
    b.iter().fold(0, |v, x| v << 8 | *x as u32)
}

fn le(b: &[u8]) -> u32 {
    b.iter().rev().fold(0, |v, x| v << 8 | *x as u32)
}

/// Skips an ID3v2 tag in front of the stream, as some taggers write one before FLAC.
fn skip_id3<R: Read + Seek>(r: &mut R) -> std::io::Result<()> {
    let head = read_n(r, 10)?;
    if &head[..3] == b"ID3" {
        let size = head[6..10]
            .iter()
            .fold(0u64, |v, x| v << 7 | (*x & 0x7f) as u64);
        let footer = if head[5] & 0x10 != 0 { 10 } else { 0 };
        r.seek(SeekFrom::Start(10 + size + footer))?;
    } else {
        r.seek(SeekFrom::Start(0))?;
    }
    Ok(())
}

/// FLAC STREAMINFO: the largest block and frame.
pub fn flac_streaminfo<R: Read + Seek>(r: &mut R, f: &mut Facts) -> Io {
    skip_id3(r)?;
    let head = read_n(r, 8)?;
    if &head[..4] != b"fLaC" || head[4] & 0x7f != 0 {
        return Err(bad());
    }
    let info = read_n(r, 10)?;
    f.max_block = be(&info[2..4]);
    f.max_frame = be(&info[7..10]);
    Ok(())
}

// WavPack header flags and metadata ids (libwavpack/wavpack.h).
const WV_BYTES_STORED: u32 = 3;
const WV_MONO: u32 = 4;
const WV_FLOAT: u32 = 0x80;
const WV_INITIAL: u32 = 0x800;
const WV_FINAL: u32 = 0x1000;
const WV_SHIFT_LSB: u32 = 13;
const WV_SHIFT_MASK: u32 = 0x1f << WV_SHIFT_LSB;
const WV_SRATE_LSB: u32 = 23;
const WV_SRATE_MASK: u32 = 0xf << WV_SRATE_LSB;
const WV_ID_LARGE: u8 = 0x80;
const WV_ID_ODD_SIZE: u8 = 0x40;
const WV_ID_DECORR_TERMS: u8 = 0x2;
const WV_ID_BITSTREAM: u8 = 0xa;
const WV_ID_SAMPLE_RATE: u8 = 0x27;
const WV_RATES: [u32; 15] = [
    6000, 8000, 9600, 11025, 12000, 16000, 22050, 24000, 32000, 44100, 48000, 64000, 88200, 96000,
    192000,
];

/// The first WavPack block with samples, read as `wv.c` reads it.
pub fn wavpack_first_block<R: Read + Seek>(r: &mut R, f: &mut Facts) -> Io {
    let mut data = Vec::new();
    r.take(1 << 20).read_to_end(&mut data)?;
    let mut at = 0;
    let (size, flags) = loop {
        let h = data.get(at..at + 32).ok_or_else(bad)?;
        let version = le(&h[8..10]);
        if &h[..4] == b"wvpk" && (0x402..=0x410).contains(&version) {
            let samples = le(&h[20..24]);
            let flags = le(&h[24..28]);
            if samples > 0 && flags & WV_INITIAL != 0 {
                break (le(&h[4..8]) as usize + 8, flags);
            }
        }
        at += 1;
    };
    let block = data.get(at..at + size).ok_or_else(bad)?;
    f.multichannel = flags & WV_FINAL == 0;
    f.channels = if flags & WV_MONO != 0 { 1 } else { 2 };
    f.float = flags & WV_FLOAT != 0;
    f.bits =
        (((flags & WV_BYTES_STORED) + 1) * 8 - ((flags & WV_SHIFT_MASK) >> WV_SHIFT_LSB)) as u8;
    let srate = ((flags & WV_SRATE_MASK) >> WV_SRATE_LSB) as usize;
    if let Some(rate) = WV_RATES.get(srate) {
        f.rate = *rate;
    }
    let mut terms = 0;
    let mut used = 32;
    while used + 2 <= block.len() {
        let id = block[used];
        let mut length = (block[used + 1] as usize) << 1;
        let mut head = 2;
        if id & WV_ID_LARGE != 0 {
            let more = block.get(used + 2..used + 4).ok_or_else(bad)?;
            length += (more[0] as usize) << 9 | (more[1] as usize) << 17;
            head = 4;
        }
        let bytes = if id & WV_ID_ODD_SIZE != 0 {
            length.saturating_sub(1)
        } else {
            length
        };
        let kind = id & !(WV_ID_LARGE | WV_ID_ODD_SIZE);
        if kind == WV_ID_BITSTREAM {
            break;
        }
        if kind == WV_ID_DECORR_TERMS {
            terms = bytes.min(16) as u8;
        } else if kind == WV_ID_SAMPLE_RATE && bytes == 3 {
            let item = block.get(used + head..used + head + 3).ok_or_else(bad)?;
            f.rate = le(item);
        }
        used += head + length;
    }
    f.terms = Some(terms);
    Ok(())
}

/// The WAV `fmt ` chunk.
pub fn wav_format<R: Read + Seek>(r: &mut R, f: &mut Facts) -> Io {
    let head = read_n(r, 12)?;
    if &head[8..12] != b"WAVE" {
        return Err(bad());
    }
    f.riff = &head[..4] == b"RIFF";
    loop {
        let chunk = read_n(r, 8)?;
        let size = le(&chunk[4..8]) as u64;
        if &chunk[..4] == b"fmt " {
            let fmt = read_n(r, size.min(40) as usize)?;
            if fmt.len() < 16 {
                return Err(bad());
            }
            let mut tag = le(&fmt[0..2]) as u16;
            f.channels = le(&fmt[2..4]) as u8;
            f.rate = le(&fmt[4..8]);
            let align = le(&fmt[12..14]);
            f.bits = le(&fmt[14..16]) as u8;
            if tag == 0xfffe {
                f.extensible = true;
                if fmt.len() >= 26 {
                    tag = le(&fmt[24..26]) as u16;
                }
            }
            f.wav_tag = tag;
            f.float = tag == 3;
            f.width = if f.channels > 0 {
                (align / f.channels as u32) as u8
            } else {
                0
            };
            return Ok(());
        }
        r.seek(SeekFrom::Current((size + (size & 1)) as i64))?;
    }
}

/// The AIFF `COMM` chunk, with the AIFF-C compression type.
pub fn aiff_common<R: Read + Seek>(r: &mut R, f: &mut Facts) -> Io {
    let head = read_n(r, 12)?;
    if &head[..4] != b"FORM" || !matches!(&head[8..12], b"AIFF" | b"AIFC") {
        return Err(bad());
    }
    let aifc = &head[8..12] == b"AIFC";
    loop {
        let chunk = read_n(r, 8)?;
        let size = be(&chunk[4..8]) as u64;
        if &chunk[..4] == b"COMM" {
            let comm = read_n(r, size.min(64) as usize)?;
            if comm.len() < 18 {
                return Err(bad());
            }
            f.channels = be(&comm[0..2]) as u8;
            f.bits = be(&comm[6..8]) as u8;
            f.rate = extended_rate(&comm[8..18]);
            if aifc && comm.len() >= 22 {
                let kind = String::from_utf8_lossy(&comm[18..22]).into_owned();
                f.float = matches!(kind.as_str(), "fl32" | "FL32" | "fl64" | "FL64");
                f.aiff_compression = Some(kind);
            }
            return Ok(());
        }
        r.seek(SeekFrom::Current((size + (size & 1)) as i64))?;
    }
}

/// An 80-bit IEEE extended number, as AIFF stores its sample rate.
fn extended_rate(b: &[u8]) -> u32 {
    let exponent = (be(&b[0..2]) & 0x7fff) as i32 - 16383;
    let mantissa = u64::from_be_bytes(b[2..10].try_into().unwrap_or_default());
    if !(0..=31).contains(&exponent) {
        return 0;
    }
    (mantissa >> (63 - exponent)) as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn facts(kind: Kind, rate: u32, bits: u8, channels: u8) -> Facts {
        Facts {
            kind,
            rate,
            bits,
            channels,
            riff: true,
            wav_tag: 1,
            width: bits.div_ceil(8),
            ..Default::default()
        }
    }

    fn problems(f: Facts) -> Vec<TrackProblem> {
        assess(&f).problems
    }

    #[test]
    fn flac_follows_its_readme() {
        assert_eq!(
            assess(&facts(Kind::Flac, 44_100, 16, 2)).needs,
            Some("flac")
        );
        assert!(problems(facts(Kind::Flac, 44_100, 16, 2)).is_empty());
        assert_eq!(
            problems(facts(Kind::Flac, 96_000, 24, 2)),
            [TrackProblem::Converted]
        );
        assert_eq!(
            problems(facts(Kind::Flac, 192_000, 24, 2)),
            [TrackProblem::SampleRateTooHigh { max: 96_000 }]
        );
        assert_eq!(
            problems(facts(Kind::Flac, 44_100, 16, 6)),
            [TrackProblem::TooManyChannels]
        );
        assert_eq!(
            problems(facts(Kind::Flac, 6_000, 16, 1)),
            [TrackProblem::SampleRateTooLow]
        );
        let mut wide = facts(Kind::Flac, 44_100, 16, 2);
        wide.max_block = 32_768;
        assert!(problems(wide)[0].skips());
        let mut big = facts(Kind::Flac, 44_100, 16, 2);
        big.max_frame = 200_000;
        assert!(problems(big)[0].skips());
    }

    #[test]
    fn opus_vorbis_and_speex() {
        assert_eq!(
            assess(&facts(Kind::Opus, 48_000, 0, 2)),
            Playback {
                needs: Some("opus"),
                problems: vec![]
            }
        );
        assert_eq!(
            problems(facts(Kind::Opus, 48_000, 0, 6)),
            [TrackProblem::TooManyChannels]
        );
        let mut video = facts(Kind::Opus, 48_000, 0, 2);
        video.streams = 2;
        assert!(problems(video)[0].skips());
        assert_eq!(
            assess(&facts(Kind::Vorbis, 44_100, 0, 2)).needs,
            Some("vorbis")
        );
        assert_eq!(
            problems(facts(Kind::Vorbis, 96_000, 0, 2)),
            [TrackProblem::SampleRateTooHigh { max: 48_000 }]
        );
        let speex = assess(&facts(Kind::Speex, 16_000, 0, 1));
        assert_eq!(speex.needs, None);
        assert!(speex.problems[0].skips());
    }

    #[test]
    fn wavpack_refuses_by_mode() {
        let wv = |rate, bits, terms| Facts {
            terms: Some(terms),
            ..facts(Kind::WavPack, rate, bits, 2)
        };
        assert_eq!(assess(&wv(44_100, 16, 16)).needs, Some("wavpack"));
        assert!(
            problems(wv(44_100, 16, 16)).is_empty(),
            "very high mode is fine at 16 bits"
        );
        assert_eq!(
            problems(wv(48_000, 24, 10)),
            [TrackProblem::Converted],
            "high mode at 24 bits"
        );
        assert!(
            problems(wv(48_000, 24, 16))[0].skips(),
            "very high mode above 16 bits"
        );
        assert_eq!(
            problems(wv(96_000, 24, 5)),
            [TrackProblem::Converted],
            "normal mode at 96 kHz"
        );
        assert!(
            problems(wv(96_000, 24, 10))[0].skips(),
            "high mode above 48 kHz"
        );
        assert_eq!(
            problems(wv(192_000, 16, 2)),
            [TrackProblem::SampleRateTooHigh { max: 96_000 }]
        );
        let multi = Facts {
            multichannel: true,
            ..wv(44_100, 16, 2)
        };
        assert_eq!(problems(multi), [TrackProblem::TooManyChannels]);
        let float = Facts {
            float: true,
            ..wv(44_100, 32, 2)
        };
        assert_eq!(problems(float), [TrackProblem::Converted]);
    }

    #[test]
    fn wav_goes_to_apple_or_hires_wav() {
        assert_eq!(
            assess(&facts(Kind::Wav, 44_100, 16, 2)),
            Playback::default()
        );
        assert_eq!(assess(&facts(Kind::Wav, 44_100, 8, 1)).needs, None);
        let hires = assess(&facts(Kind::Wav, 96_000, 24, 2));
        assert_eq!(hires.needs, Some("hires-wav"));
        assert_eq!(hires.problems, [TrackProblem::Converted]);
        let ext = Facts {
            extensible: true,
            ..facts(Kind::Wav, 44_100, 16, 2)
        };
        assert_eq!(
            assess(&ext),
            Playback {
                needs: Some("hires-wav"),
                problems: vec![]
            }
        );
        let float = Facts {
            wav_tag: 3,
            float: true,
            width: 4,
            ..facts(Kind::Wav, 44_100, 32, 2)
        };
        assert_eq!(assess(&float).problems, [TrackProblem::Converted]);
        assert_eq!(
            problems(facts(Kind::Wav, 192_000, 24, 2)),
            [TrackProblem::SampleRateTooHigh { max: 96_000 }]
        );
        assert_eq!(
            problems(facts(Kind::Wav, 48_000, 24, 6)),
            [TrackProblem::TooManyChannels]
        );
    }

    #[test]
    fn aiff_needs_hires_wav_except_other_compressions() {
        assert_eq!(
            assess(&facts(Kind::Aiff, 44_100, 16, 2)).needs,
            Some("hires-wav")
        );
        let sowt = Facts {
            aiff_compression: Some("sowt".into()),
            ..facts(Kind::Aiff, 44_100, 16, 2)
        };
        assert_eq!(assess(&sowt).needs, Some("hires-wav"));
        let ima4 = Facts {
            aiff_compression: Some("ima4".into()),
            ..facts(Kind::Aiff, 44_100, 16, 2)
        };
        assert_eq!(assess(&ima4).needs, None);
    }

    #[test]
    fn apple_formats_need_nothing() {
        assert_eq!(assess(&facts(Kind::Mp3, 44_100, 0, 2)), Playback::default());
        assert_eq!(
            assess(&facts(Kind::Mp4, 48_000, 16, 2)),
            Playback::default()
        );
    }

    #[test]
    fn reads_flac_streaminfo() {
        let mut bytes = b"fLaC\x00\x00\x00\x22".to_vec();
        bytes.extend([0x10, 0x00, 0x80, 0x00, 0, 0, 0, 0x03, 0x00, 0x00]);
        bytes.extend([0; 24]);
        let mut f = Facts::default();
        flac_streaminfo(&mut Cursor::new(bytes), &mut f).unwrap();
        assert_eq!((f.max_block, f.max_frame), (32_768, 0x30000));
    }

    #[test]
    fn reads_wav_and_aiff_headers() {
        let mut wav = b"RIFF\0\0\0\0WAVEfmt \x28\0\0\0".to_vec();
        wav.extend(0xfffeu16.to_le_bytes());
        wav.extend(2u16.to_le_bytes());
        wav.extend(96_000u32.to_le_bytes());
        wav.extend(0u32.to_le_bytes());
        wav.extend(8u16.to_le_bytes()); // 4 bytes a sample
        wav.extend(24u16.to_le_bytes());
        wav.extend([22, 0, 24, 0, 0, 0, 0, 0, 1, 0]);
        wav.extend([0; 14]);
        let mut f = Facts::default();
        wav_format(&mut Cursor::new(wav), &mut f).unwrap();
        assert!(f.riff && f.extensible);
        assert_eq!(
            (f.wav_tag, f.channels, f.rate, f.bits, f.width),
            (1, 2, 96_000, 24, 4)
        );

        let mut aiff = b"FORM\0\0\0\0AIFCFVER\0\0\0\x04\0\0\0\0COMM\0\0\0\x18".to_vec();
        aiff.extend([0, 2, 0, 0, 0, 1, 0, 16]);
        aiff.extend([0x40, 0x0e, 0xac, 0x44, 0, 0, 0, 0, 0, 0]); // 44100
        aiff.extend(b"sowt\0\0");
        let mut f = Facts::default();
        aiff_common(&mut Cursor::new(aiff), &mut f).unwrap();
        assert_eq!((f.channels, f.bits, f.rate), (2, 16, 44_100));
        assert_eq!(f.aiff_compression.as_deref(), Some("sowt"));
    }

    #[test]
    fn cover_rules_and_extensions() {
        assert!(embedded_cover_read(Path::new("a/b.FLAC")));
        assert!(embedded_cover_read(Path::new("b.m4b")));
        assert!(!embedded_cover_read(Path::new("b.mp4")));
        assert!(!embedded_cover_read(Path::new("b.opus")));
        assert!(!embedded_cover_read(Path::new("b.wv")));
        assert_eq!(FOLDER_SYNC_EXTENSIONS.len(), 14);
    }

    #[test]
    fn counts_the_ogg_streams_that_start_a_file() {
        fn page(flags: u8, body: &[u8]) -> Vec<u8> {
            let mut p = b"OggS\0".to_vec();
            p.push(flags);
            p.extend([0; 20]);
            p.push(1);
            p.push(body.len() as u8);
            p.extend(body);
            p
        }
        let mut one = page(0x02, b"abc");
        one.extend(page(0, b"de"));
        let mut two = page(0x02, b"abc");
        two.extend(page(0x02, b"xyz"));
        two.extend(page(0, b"de"));
        for (bytes, expected) in [(one, 1), (two, 2)] {
            let mut f = facts(Kind::Opus, 48_000, 0, 2);
            ogg_streams(&mut bytes.as_slice(), &mut f).unwrap();
            assert_eq!(f.streams, expected);
        }
    }
}
