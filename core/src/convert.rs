//! Making a copy of a hi-res file that the iPod can play. Everything is pure Rust, so no extra
//! program is needed on Linux or Windows: symphonia decodes, a windowed-sinc resampler changes
//! the sample rate, a downmix makes stereo of more than two channels, TPDF dither covers a lower
//! bit depth, and flacenc writes the FLAC file. The original is only read.
//!
//! What can be converted: FLAC, WAV and AIFF (the formats symphonia reads and the iPod's FLAC
//! extension plays). WavPack has no pure-Rust decoder, so it cannot be converted; neither can
//! the lossy formats. Those files are skipped with a clear note.

use crate::media::{TrackInfo, TrackProblem};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use flacenc::component::BitRepr;
use flacenc::error::{SourceError, SourceErrorReason, Verify};
use flacenc::source::{Fill, Source};
use symphonia::core::audio::GenericAudioBufferRef;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

/// What to convert.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    /// Only what the iPod cannot play: above 96 kHz or more than two channels.
    #[default]
    Unplayable,
    /// Also everything above 16-bit or 48 kHz, which the iPod would convert while playing.
    SaveBattery,
}

/// What a converted copy will be.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertSpec {
    pub rate: u32,
    pub bits: u8,
    pub channels: u8,
    /// More than two channels in, stereo out.
    pub downmix: bool,
    /// For example "converted: 24-bit/192 kHz → 24-bit/96 kHz".
    pub description: String,
}

/// Formats PodSync can decode and re-encode without any other program.
pub fn can_convert(track: &TrackInfo) -> bool {
    matches!(track.format.as_str(), "FLAC" | "WAV" | "AIFF")
}

/// "44.1" or "96".
pub fn khz(rate: u32) -> String {
    if rate.is_multiple_of(1000) {
        format!("{}", rate / 1000)
    } else {
        format!("{:.1}", rate as f64 / 1000.0)
    }
}

/// The rate of a converted copy, in the same family as the original (44.1 kHz or 48 kHz) so the
/// resampling stays a clean ratio. Without `save_battery` only rates above 96 kHz change, to the
/// highest rate of the family up to 96 kHz (176.4 → 88.2, 192 → 96); with it everything above
/// 48 kHz comes down to 44.1 or 48 kHz.
pub fn target_rate(rate: u32, save_battery: bool) -> u32 {
    let family_44 = rate.is_multiple_of(44_100);
    let (low, high) = if family_44 {
        (44_100, 88_200)
    } else {
        (48_000, 96_000)
    };
    if save_battery {
        if rate > 48_000 {
            low
        } else {
            rate
        }
    } else if rate > 96_000 {
        high
    } else {
        rate
    }
}

/// Whether the iPod refuses the file for a reason a re-encode can fix.
fn hard_problem(p: &TrackProblem) -> bool {
    matches!(
        p,
        TrackProblem::TooManyChannels
            | TrackProblem::SampleRateTooHigh { .. }
            | TrackProblem::Unplayable { .. }
    )
}

/// Whether the file is one the iPod cannot play and a conversion could fix.
pub fn is_fixable(track: &TrackInfo) -> bool {
    can_convert(track)
        && !track
            .codec_problems
            .contains(&TrackProblem::SampleRateTooLow)
        && track.codec_problems.iter().any(hard_problem)
}

/// What a conversion of this file would make, or None when the file needs none (or cannot be
/// converted).
pub fn spec_for(track: &TrackInfo, mode: Mode) -> Option<ConvertSpec> {
    if !can_convert(track)
        || track
            .codec_problems
            .contains(&TrackProblem::SampleRateTooLow)
    {
        return None;
    }
    let rate = track.sample_rate?;
    let channels = track.channels.unwrap_or(2).max(1);
    let bits = track.bit_depth.unwrap_or(24);
    let battery = mode == Mode::SaveBattery;
    let soft =
        rate > 48_000 || bits > 16 || track.codec_problems.contains(&TrackProblem::Converted);
    if !(track.codec_problems.iter().any(hard_problem) || (battery && soft)) {
        return None;
    }
    let out_rate = target_rate(rate, battery);
    let out_bits = if battery { bits.min(16) } else { bits.min(24) };
    let out_channels = channels.min(2);
    let downmix = channels > 2;
    let mut description = format!(
        "converted: {bits}-bit/{} kHz → {out_bits}-bit/{} kHz",
        khz(rate),
        khz(out_rate)
    );
    if downmix {
        description.push_str(&format!(", {channels} channels → stereo"));
    }
    Some(ConvertSpec {
        rate: out_rate,
        bits: out_bits,
        channels: out_channels,
        downmix,
        description,
    })
}

/// How big a converted copy is expected to be, from the data rate: FLAC takes about the same
/// share of the raw data as the original did.
pub fn estimate_size(track: &TrackInfo, spec: &ConvertSpec) -> u64 {
    let rate = track.sample_rate.unwrap_or(spec.rate).max(1) as f64;
    let bits = track.bit_depth.unwrap_or(spec.bits).max(1) as f64;
    let channels = track.channels.unwrap_or(spec.channels).max(1) as f64;
    let ratio =
        (spec.rate as f64 / rate) * (spec.bits as f64 / bits) * (spec.channels as f64 / channels);
    (track.size as f64 * ratio.min(1.0)).ceil() as u64
}

// --- the resampler ------------------------------------------------------------------------

fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0;
    let mut term = 1.0;
    let q = x * x / 4.0;
    for k in 1..60 {
        term *= q / (k * k) as f64;
        sum += term;
        if term < 1e-14 * sum {
            break;
        }
    }
    sum
}

fn gcd(a: u64, b: u64) -> u64 {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

/// A streaming rational resampler: polyphase windowed-sinc (Kaiser, about 90 dB stopband, passband
/// flat to about 95 % of the new Nyquist rate).
pub struct Resampler {
    l: u64,
    m: u64,
    half: usize,
    /// `l` rows of `2 * half` taps.
    table: Vec<f64>,
    bufs: Vec<Vec<f64>>,
    /// Index of `bufs[_][0]` in the input stream (negative: the zeros before the start).
    base: i64,
    next_out: u64,
    input_total: u64,
    finished: bool,
}

impl Resampler {
    pub fn new(rate_in: u32, rate_out: u32, channels: usize) -> Result<Self, String> {
        let g = gcd(rate_in as u64, rate_out as u64);
        let (l, m) = (rate_out as u64 / g, rate_in as u64 / g);
        if l > 1000 {
            return Err(format!("Cannot resample {rate_in} Hz to {rate_out} Hz."));
        }
        let decimation = (rate_in as f64 / rate_out as f64).max(1.0);
        let half = ((57.1 * decimation).ceil() as usize).max(16);
        let fcn = (rate_out as f64 / rate_in as f64).min(1.0) * 0.955;
        let beta = 9.0;
        let norm = bessel_i0(beta);
        let taps = 2 * half;
        let mut table = vec![0.0; l as usize * taps];
        for p in 0..l as usize {
            let row = &mut table[p * taps..(p + 1) * taps];
            let mut sum = 0.0;
            for (k, slot) in row.iter_mut().enumerate() {
                let tau = (half as f64 - 1.0 - k as f64) + p as f64 / l as f64;
                let x = tau / half as f64;
                let window = if x.abs() < 1.0 {
                    bessel_i0(beta * (1.0 - x * x).sqrt()) / norm
                } else {
                    0.0
                };
                let a = std::f64::consts::PI * fcn * tau;
                let sinc = if a.abs() < 1e-12 { 1.0 } else { a.sin() / a };
                *slot = fcn * sinc * window;
                sum += *slot;
            }
            for slot in row.iter_mut() {
                *slot /= sum;
            }
        }
        Ok(Self {
            l,
            m,
            half,
            table,
            bufs: vec![vec![0.0; half]; channels],
            base: -(half as i64),
            next_out: 0,
            input_total: 0,
            finished: false,
        })
    }

    /// Adds input frames, one slice per channel (all the same length).
    pub fn push(&mut self, planar: &[Vec<f64>]) {
        for (buf, input) in self.bufs.iter_mut().zip(planar) {
            buf.extend_from_slice(input);
        }
        self.input_total += planar.first().map_or(0, Vec::len) as u64;
    }

    /// Marks the end of the input; the rest comes out of the next `pull`.
    pub fn finish(&mut self) {
        if !self.finished {
            self.finished = true;
            for buf in &mut self.bufs {
                buf.extend(std::iter::repeat_n(0.0, self.half + 1));
            }
        }
    }

    fn total_out(&self) -> u64 {
        (self.input_total * self.l).div_ceil(self.m)
    }

    /// Everything that can be produced now, one vector per channel.
    pub fn pull(&mut self) -> Vec<Vec<f64>> {
        let taps = 2 * self.half;
        let mut out: Vec<Vec<f64>> = vec![Vec::new(); self.bufs.len()];
        let limit = if self.finished {
            self.total_out()
        } else {
            u64::MAX
        };
        loop {
            if self.next_out >= limit {
                break;
            }
            let pos = self.next_out * self.m;
            let i0 = (pos / self.l) as i64;
            let phase = (pos % self.l) as usize;
            let start = i0 + 1 - self.half as i64 - self.base;
            let len = self.bufs[0].len() as i64;
            if start + taps as i64 > len {
                break;
            }
            let row = &self.table[phase * taps..(phase + 1) * taps];
            for (ch, buf) in self.bufs.iter().enumerate() {
                let window = &buf[start as usize..start as usize + taps];
                let acc: f64 = row.iter().zip(window).map(|(h, x)| h * x).sum();
                out[ch].push(acc);
            }
            self.next_out += 1;
        }
        // Forget the input that later outputs no longer need.
        let next_start =
            (self.next_out * self.m / self.l) as i64 + 1 - self.half as i64 - self.base;
        if next_start > 65_536 {
            for buf in &mut self.bufs {
                buf.drain(..next_start as usize);
            }
            self.base += next_start;
        }
        out
    }
}

// --- the downmix --------------------------------------------------------------------------

/// How much of each input channel goes to the left and right output, for the usual channel
/// orders of WAV and FLAC (L R C LFE Ls Rs …). The low-frequency channel is dropped. The
/// weights are scaled so that the sum for either side is 1 and the downmix never clips.
pub fn downmix_weights(channels: usize) -> Vec<(f64, f64)> {
    const H: f64 = std::f64::consts::FRAC_1_SQRT_2;
    let mut w: Vec<(f64, f64)> = match channels {
        0 | 1 => vec![(1.0, 1.0); channels],
        2 => vec![(1.0, 0.0), (0.0, 1.0)],
        3 => vec![(1.0, 0.0), (0.0, 1.0), (H, H)],
        4 => vec![(1.0, 0.0), (0.0, 1.0), (H, 0.0), (0.0, H)],
        5 => vec![(1.0, 0.0), (0.0, 1.0), (H, H), (H, 0.0), (0.0, H)],
        6 => vec![
            (1.0, 0.0),
            (0.0, 1.0),
            (H, H),
            (0.0, 0.0),
            (H, 0.0),
            (0.0, H),
        ],
        7 => vec![
            (1.0, 0.0),
            (0.0, 1.0),
            (H, H),
            (0.0, 0.0),
            (0.5, 0.5),
            (H, 0.0),
            (0.0, H),
        ],
        8 => vec![
            (1.0, 0.0),
            (0.0, 1.0),
            (H, H),
            (0.0, 0.0),
            (H, 0.0),
            (0.0, H),
            (H, 0.0),
            (0.0, H),
        ],
        n => (0..n)
            .map(|i| if i % 2 == 0 { (1.0, 0.0) } else { (0.0, 1.0) })
            .collect(),
    };
    let left: f64 = w.iter().map(|x| x.0).sum();
    let right: f64 = w.iter().map(|x| x.1).sum();
    let scale = left.max(right).max(1e-9);
    for x in &mut w {
        x.0 /= scale;
        x.1 /= scale;
    }
    w
}

// --- reading ------------------------------------------------------------------------------

struct Reader {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    rate: u32,
    channels: usize,
    bits: u8,
    frames: Option<u64>,
    /// Interleaved samples of the last packet, as -1.0 … 1.0.
    samples: Vec<f64>,
}

impl Reader {
    fn open(path: &Path, verify: bool) -> Result<Self, String> {
        let failed = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
        let file = std::fs::File::open(crate::paths::long(path)).map_err(|e| failed(&e))?;
        let mss = MediaSourceStream::new(Box::new(file), Default::default());
        let mut hint = Hint::new();
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(ext);
        }
        let format = symphonia::default::get_probe()
            .probe(
                &hint,
                mss,
                FormatOptions::default(),
                MetadataOptions::default(),
            )
            .map_err(|e| failed(&e))?;
        let track = format
            .default_track(TrackType::Audio)
            .ok_or_else(|| failed(&"no audio track"))?;
        let params = track
            .codec_params
            .as_ref()
            .and_then(|p| p.audio())
            .ok_or_else(|| failed(&"no audio parameters"))?;
        let rate = params
            .sample_rate
            .ok_or_else(|| failed(&"unknown sample rate"))?;
        let channels = params.channels.as_ref().map_or(0, |c| c.count());
        let bits = params.bits_per_sample.unwrap_or(0) as u8;
        let frames = track.num_frames;
        let mut options = AudioDecoderOptions::default();
        options.verify = verify;
        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(params, &options)
            .map_err(|e| failed(&e))?;
        let track_id = track.id;
        Ok(Self {
            format,
            decoder,
            track_id,
            rate,
            channels,
            bits,
            frames,
            samples: Vec::new(),
        })
    }

    /// Decodes the next packet into `samples`. Ok(false) at the end of the file.
    fn next(&mut self) -> Result<bool, String> {
        loop {
            let packet = match self.format.next_packet() {
                Ok(Some(p)) => p,
                Ok(None) => return Ok(false),
                Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                    return Ok(false)
                }
                Err(e) => return Err(e.to_string()),
            };
            if packet.track_id != self.track_id {
                continue;
            }
            let decoded: GenericAudioBufferRef<'_> =
                self.decoder.decode(&packet).map_err(|e| e.to_string())?;
            let channels = decoded.spec().channels().count();
            if channels != self.channels {
                self.channels = channels;
            }
            self.samples.clear();
            decoded.copy_to_vec_interleaved::<f64>(&mut self.samples);
            return Ok(true);
        }
    }

    /// Whether the decoder's own check of the audio (FLAC's MD5) passed, when it has one.
    fn verified(&mut self) -> Option<bool> {
        self.decoder.finalize().verify_ok
    }
}

// --- the pipeline -------------------------------------------------------------------------

struct Rng(u64);

impl Rng {
    fn unit(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

struct Pipe<'a> {
    reader: Reader,
    weights: Option<Vec<(f64, f64)>>,
    resampler: Option<Resampler>,
    out_channels: usize,
    out_bits: u8,
    out_rate: u32,
    dither: bool,
    rng: Rng,
    /// Interleaved samples ready for the encoder.
    queue: Vec<i32>,
    cursor: usize,
    done: bool,
    frames_in: u64,
    frames_out: u64,
    cancel: &'a AtomicBool,
    cancelled: bool,
    error: Option<String>,
    progress: &'a mut dyn FnMut(f32),
}

impl Pipe<'_> {
    fn quantize(&mut self, x: f64) -> i32 {
        let scale = (1i64 << (self.out_bits - 1)) as f64;
        let mut v = x * scale;
        if self.dither {
            // Triangular dither of ±1 LSB of the new depth.
            v += self.rng.unit() - self.rng.unit();
        }
        v.round().clamp(-scale, scale - 1.0) as i32
    }

    fn emit(&mut self, planar: &[Vec<f64>]) {
        let frames = planar.first().map_or(0, Vec::len);
        for i in 0..frames {
            for ch in planar {
                let q = self.quantize(ch[i]);
                self.queue.push(q);
            }
        }
        self.frames_out += frames as u64;
    }

    /// Decodes and processes one more packet. Returns false when nothing more will come.
    fn refill(&mut self) -> bool {
        if self.done {
            return false;
        }
        if self.cancel.load(Ordering::Relaxed) {
            self.cancelled = true;
            self.done = true;
            return false;
        }
        match self.reader.next() {
            Err(e) => {
                self.error = Some(e);
                self.done = true;
                false
            }
            Ok(false) => {
                self.done = true;
                if let Some(r) = &mut self.resampler {
                    r.finish();
                    let planar = r.pull();
                    self.emit(&planar);
                }
                true
            }
            Ok(true) => {
                let src_ch = self.reader.channels.max(1);
                let frames = self.reader.samples.len() / src_ch;
                self.frames_in += frames as u64;
                let mut planar: Vec<Vec<f64>> = vec![Vec::with_capacity(frames); self.out_channels];
                for frame in self.reader.samples.chunks_exact(src_ch) {
                    match &self.weights {
                        Some(w) if self.out_channels == 2 => {
                            let (mut l, mut r) = (0.0, 0.0);
                            for (x, (wl, wr)) in frame.iter().zip(w) {
                                l += x * wl;
                                r += x * wr;
                            }
                            planar[0].push(l);
                            planar[1].push(r);
                        }
                        _ => {
                            for (c, out) in planar.iter_mut().enumerate() {
                                out.push(frame.get(c).copied().unwrap_or(0.0));
                            }
                        }
                    }
                }
                let ready = match &mut self.resampler {
                    Some(r) => {
                        r.push(&planar);
                        r.pull()
                    }
                    None => planar,
                };
                self.emit(&ready);
                if let Some(total) = self.reader.frames.filter(|t| *t > 0) {
                    (self.progress)((self.frames_in as f32 / total as f32).min(1.0));
                }
                true
            }
        }
    }
}

impl Source for Pipe<'_> {
    fn channels(&self) -> usize {
        self.out_channels
    }

    fn bits_per_sample(&self) -> usize {
        self.out_bits as usize
    }

    fn sample_rate(&self) -> usize {
        self.out_rate as usize
    }

    fn read_samples<F: Fill>(
        &mut self,
        block_size: usize,
        dest: &mut F,
    ) -> Result<usize, SourceError> {
        let wanted = block_size * self.out_channels;
        while self.queue.len() - self.cursor < wanted && self.refill() {}
        if self.error.is_some() || self.cancelled {
            return Err(SourceError::by_reason(SourceErrorReason::InvalidFormat));
        }
        let available = self.queue.len() - self.cursor;
        let take = available.min(wanted) / self.out_channels * self.out_channels;
        if take > 0 {
            dest.fill_interleaved(&self.queue[self.cursor..self.cursor + take])?;
            self.cursor += take;
            if self.cursor > 1 << 20 {
                self.queue.drain(..self.cursor);
                self.cursor = 0;
            }
        }
        Ok(take / self.out_channels)
    }
}

/// Why a conversion stopped.
#[derive(Debug, Clone, PartialEq)]
pub enum ConvertError {
    Cancelled,
    Failed(String),
}

impl std::fmt::Display for ConvertError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => write!(f, "cancelled"),
            Self::Failed(e) => write!(f, "{e}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Converted {
    pub frames_in: u64,
    pub frames_out: u64,
    pub rate_in: u32,
}

/// Decodes `source`, converts it as `spec` says and writes a FLAC file to `dest`, with the tags
/// and pictures of the source. `dest` must not exist. The finished file is decoded again and
/// its length compared with the source's before this returns Ok; on any failure (or when `cancel`
/// is set) nothing is left at `dest`.
pub fn convert_file(
    source: &Path,
    dest: &Path,
    spec: &ConvertSpec,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f32),
) -> Result<Converted, ConvertError> {
    let result = convert_inner(source, dest, spec, cancel, progress);
    if result.is_err() {
        let _ = std::fs::remove_file(crate::paths::long(dest));
    }
    result
}

fn convert_inner(
    source: &Path,
    dest: &Path,
    spec: &ConvertSpec,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f32),
) -> Result<Converted, ConvertError> {
    let fail = |e: String| ConvertError::Failed(e);
    let reader = Reader::open(source, false).map_err(fail)?;
    let (rate_in, src_ch, src_bits) = (reader.rate, reader.channels.max(1), reader.bits);
    let out_channels = (spec.channels as usize).min(src_ch).max(1);
    let weights = (src_ch > 2 && out_channels == 2).then(|| downmix_weights(src_ch));
    let resampler = if spec.rate != rate_in {
        Some(Resampler::new(rate_in, spec.rate, out_channels).map_err(fail)?)
    } else {
        None
    };
    let mut pipe = Pipe {
        reader,
        weights,
        resampler,
        out_channels,
        out_bits: spec.bits.clamp(8, 24),
        out_rate: spec.rate,
        dither: src_bits == 0 || spec.bits < src_bits,
        rng: Rng(0x9E37_79B9_7F4A_7C15),
        queue: Vec::new(),
        cursor: 0,
        done: false,
        frames_in: 0,
        frames_out: 0,
        cancel,
        cancelled: false,
        error: None,
        progress,
    };
    let config = flacenc::config::Encoder::default()
        .into_verified()
        .map_err(|e| fail(format!("FLAC encoder settings: {e:?}")))?;
    let block = 4096;
    let stream = flacenc::encode_with_fixed_block_size(&config, &mut pipe, block);
    if pipe.cancelled {
        return Err(ConvertError::Cancelled);
    }
    if let Some(e) = pipe.error.take() {
        return Err(fail(format!("{}: {e}", source.display())));
    }
    let mut stream = stream.map_err(|e| fail(format!("FLAC encoding failed: {e}")))?;
    // flacenc counts the short last block as the minimum block size, which makes decoders take
    // the stream for one with variable block sizes. The spec leaves the last block out.
    stream
        .stream_info_mut()
        .set_block_sizes(block, block)
        .map_err(|e| fail(format!("FLAC encoding failed: {e:?}")))?;
    let mut sink = flacenc::bitsink::ByteSink::new();
    stream
        .write(&mut sink)
        .map_err(|e| fail(format!("FLAC encoding failed: {e}")))?;
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(crate::paths::long(dir))
            .map_err(|e| fail(crate::io_err(dir.display(), e)))?;
    }
    {
        use std::io::Write;
        let mut file = std::fs::File::options()
            .write(true)
            .create_new(true)
            .open(crate::paths::long(dest))
            .map_err(|e| fail(crate::io_err(dest.display(), e)))?;
        file.write_all(sink.as_slice())
            .map_err(|e| fail(crate::io_err(dest.display(), e)))?;
        file.sync_all()
            .map_err(|e| fail(crate::io_err(dest.display(), e)))?;
    }
    let converted = Converted {
        frames_in: pipe.frames_in,
        frames_out: pipe.frames_out,
        rate_in,
    };
    copy_tags(source, dest, spec.downmix).map_err(fail)?;
    verify_converted(dest, &converted)?;
    Ok(converted)
}

/// Gives the FLAC file the tags and pictures of the source.
fn copy_tags(source: &Path, dest: &Path, downmixed: bool) -> Result<(), String> {
    use lofty::prelude::*;
    let from = crate::media::open(source)?;
    let Some(tag) = from.primary_tag().or_else(|| from.first_tag()) else {
        return Ok(());
    };
    let mut tag = tag.clone();
    tag.re_map(lofty::tag::TagType::VorbisComments);
    if downmixed {
        // The downmix changes the loudness, so the source's ReplayGain values no longer fit.
        for key in [
            ItemKey::ReplayGainAlbumGain,
            ItemKey::ReplayGainAlbumPeak,
            ItemKey::ReplayGainTrackGain,
            ItemKey::ReplayGainTrackPeak,
        ] {
            tag.remove_key(key);
        }
    }
    let mut to = crate::media::open(dest)?;
    to.insert_tag(tag);
    to.save_to_path(dest, lofty::config::WriteOptions::default())
        .map_err(|e| format!("Could not write tags to {}: {e}", dest.display()))
}

/// Decodes the converted file again and checks its length against the source's: within 3 ms.
pub fn verify_converted(dest: &Path, converted: &Converted) -> Result<(), ConvertError> {
    let fail =
        |e: String| ConvertError::Failed(format!("Verification of {} failed: {e}", dest.display()));
    let mut reader = Reader::open(dest, true).map_err(fail)?;
    let mut frames = 0u64;
    while reader.next().map_err(fail)? {
        frames += (reader.samples.len() / reader.channels.max(1)) as u64;
    }
    if reader.verified() == Some(false) {
        return Err(fail("the audio checksum does not match".into()));
    }
    let wanted_ms = converted.frames_in as f64 * 1000.0 / converted.rate_in as f64;
    let got_ms = frames as f64 * 1000.0 / reader.rate as f64;
    if (wanted_ms - got_ms).abs() > 3.0 {
        return Err(fail(format!(
            "it is {got_ms:.0} ms long instead of {wanted_ms:.0} ms"
        )));
    }
    Ok(())
}

/// Decodes a whole file to interleaved samples between -1 and 1: (rate, channels, samples).
/// For tests and tools; conversion itself streams.
pub fn decode_all(path: &Path) -> Result<(u32, usize, Vec<f64>), String> {
    let mut reader = Reader::open(path, false)?;
    let mut all = Vec::new();
    while reader.next()? {
        all.extend_from_slice(&reader.samples);
    }
    Ok((reader.rate, reader.channels, all))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(rate: u32, freq: f64, seconds: f64) -> Vec<f64> {
        (0..(rate as f64 * seconds) as usize)
            .map(|n| 0.5 * (2.0 * std::f64::consts::PI * freq * n as f64 / rate as f64).sin())
            .collect()
    }

    fn resample(input: &[f64], from: u32, to: u32) -> Vec<f64> {
        let mut r = Resampler::new(from, to, 1).unwrap();
        let mut out = Vec::new();
        for chunk in input.chunks(1000) {
            r.push(&[chunk.to_vec()]);
            out.extend(r.pull().remove(0));
        }
        r.finish();
        out.extend(r.pull().remove(0));
        out
    }

    fn peak(x: &[f64]) -> f64 {
        x.iter().fold(0.0f64, |m, v| m.max(v.abs()))
    }

    #[test]
    fn the_target_rate_stays_in_the_family() {
        assert_eq!(target_rate(192_000, false), 96_000);
        assert_eq!(target_rate(176_400, false), 88_200);
        assert_eq!(target_rate(352_800, false), 88_200);
        assert_eq!(target_rate(96_000, false), 96_000);
        assert_eq!(target_rate(44_100, false), 44_100);
        assert_eq!(target_rate(192_000, true), 48_000);
        assert_eq!(target_rate(176_400, true), 44_100);
        assert_eq!(target_rate(96_000, true), 48_000);
        assert_eq!(target_rate(88_200, true), 44_100);
        assert_eq!(target_rate(44_100, true), 44_100);
        assert_eq!(khz(44_100), "44.1");
        assert_eq!(khz(192_000), "192");
    }

    #[test]
    fn resampling_keeps_a_tone_and_the_length() {
        for (from, to) in [
            (192_000, 96_000),
            (176_400, 88_200),
            (96_000, 48_000),
            (88_200, 44_100),
            (192_000, 48_000),
            (64_000, 48_000),
        ] {
            let input = sine(from, 1000.0, 1.0);
            let out = resample(&input, from, to);
            assert_eq!(
                out.len() as u64,
                (input.len() as u64 * to as u64).div_ceil(from as u64),
                "{from}→{to}"
            );
            let mid = &out[out.len() / 4..out.len() * 3 / 4];
            assert!(
                (peak(mid) - 0.5).abs() < 0.002,
                "{from}→{to}: peak {}",
                peak(mid)
            );
            // The tone itself, not just its size: compare with the ideal sine.
            let err = mid
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    let n = i + out.len() / 4;
                    (v - 0.5 * (2.0 * std::f64::consts::PI * 1000.0 * n as f64 / to as f64).sin())
                        .abs()
                })
                .fold(0.0f64, f64::max);
            assert!(err < 0.002, "{from}→{to}: error {err}");
        }
    }

    #[test]
    fn resampling_removes_what_the_new_rate_cannot_hold() {
        // 30 kHz is above the Nyquist rate of 48 kHz and would fold down to 18 kHz.
        let out = resample(&sine(96_000, 30_000.0, 1.0), 96_000, 48_000);
        assert!(peak(&out[out.len() / 4..out.len() * 3 / 4]) < 0.001);
        // 20 kHz still passes.
        let out = resample(&sine(88_200, 19_000.0, 1.0), 88_200, 44_100);
        assert!(peak(&out[out.len() / 4..out.len() * 3 / 4]) > 0.45);
    }

    #[test]
    fn a_short_input_gives_the_right_number_of_frames() {
        for n in [0usize, 1, 5, 100] {
            let out = resample(&vec![0.25; n], 192_000, 96_000);
            assert_eq!(out.len(), n.div_ceil(2));
        }
    }

    #[test]
    fn downmix_never_clips_and_drops_the_lfe() {
        for channels in 3..=8 {
            let w = downmix_weights(channels);
            assert_eq!(w.len(), channels);
            let (l, r): (f64, f64) = w.iter().fold((0.0, 0.0), |a, x| (a.0 + x.0, a.1 + x.1));
            assert!(l <= 1.0 + 1e-9 && r <= 1.0 + 1e-9, "{channels}: {l} {r}");
            assert!(l > 0.4 && r > 0.4);
        }
        let w = downmix_weights(6);
        assert_eq!(w[3], (0.0, 0.0), "LFE");
    }
}
