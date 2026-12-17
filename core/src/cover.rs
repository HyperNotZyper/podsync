//! Album covers in the form Folder Sync handles reliably: baseline JPEG,
//! at most 320x320, 4:2:0 chroma subsampling, no EXIF or ICC metadata.

use crate::Result;
use image::imageops::FilterType;
use jpeg_encoder::{ColorType, Encoder, SamplingFactor};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Largest side of a cover written to the iPod.
pub const MAX_SIDE: u32 = 320;

/// Names Folder Sync reads as the cover of a folder, without regard to case
/// (`libsync.c`, extensions 6e9d2a6). PodSync itself writes cover.jpg.
pub const COVER_NAMES: &[&str] = &[
    "cover.jpg",
    "cover.jpeg",
    "folder.jpg",
    "front.jpg",
    "albumart.jpg",
    "cover.png",
    "folder.png",
    "front.png",
    "albumart.png",
];

fn is_cover_name(name: &str) -> bool {
    COVER_NAMES.iter().any(|n| n.eq_ignore_ascii_case(name))
}

fn files(dir: &Path) -> Vec<(String, PathBuf, u64)> {
    let mut out: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let meta = e.metadata().ok().filter(|m| m.is_file())?;
            Some((
                e.file_name().to_string_lossy().into_owned(),
                e.path(),
                meta.len(),
            ))
        })
        .collect();
    // Folder Sync sorts a folder by the bytes of the names, so "Folder.jpg" comes before
    // "cover.jpg", and takes the first non-empty file with a cover name.
    out.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    out
}

/// The cover Folder Sync picks up in an iPod folder.
pub fn ipod_cover_file(dir: &Path) -> Option<PathBuf> {
    files(dir)
        .into_iter()
        .find(|(name, _, size)| *size > 0 && !name.starts_with("._") && is_cover_name(name))
        .map(|(_, path, _)| path)
}

/// A cover image next to the music in the source library, by the same names.
pub fn source_cover_file(dir: &Path) -> Option<PathBuf> {
    ipod_cover_file(dir)
}

/// Whether a cover file meets every known requirement (see docs/covers.md): a JPEG that is
/// exactly 320x320, baseline, 4:2:0, 8-bit, without restart markers or extra metadata, or a
/// 320x320 PNG. It cannot tell whether the iPod accepts it; the Folder Sync log says that.
pub fn shows_well(data: &[u8]) -> bool {
    cover_reasons(data).is_empty()
}

/// Which known requirements a cover file breaks, in plain words; empty when it meets them all.
pub fn cover_reasons(data: &[u8]) -> Vec<CoverReason> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        return match png_size(data) {
            Some((MAX_SIDE, MAX_SIDE)) => Vec::new(),
            Some((w, h)) => vec![CoverReason::new(
                "size",
                format!("not {MAX_SIDE}\u{d7}{MAX_SIDE} ({w}\u{d7}{h})"),
            )],
            None => vec![CoverReason::new("unreadable", "not a valid PNG")],
        };
    }
    match inspect_jpeg(data) {
        Some(facts) => facts.reasons(),
        None => vec![CoverReason::new("unreadable", "not a valid JPEG")],
    }
}

fn png_size(data: &[u8]) -> Option<(u32, u32)> {
    let w = u32::from_be_bytes(data.get(16..20)?.try_into().ok()?);
    let h = u32::from_be_bytes(data.get(20..24)?.try_into().ok()?);
    (w > 0 && h > 0).then_some((w, h))
}

/// One broken requirement: a stable code for logic and tests, and words for the user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverReason {
    pub code: String,
    pub text: String,
}

impl CoverReason {
    fn new(code: &str, text: impl Into<String>) -> Self {
        CoverReason {
            code: code.into(),
            text: text.into(),
        }
    }
}

/// How the cover is made: Profile A is the default, B is the fallback with optimized Huffman
/// tables. Both are 320x320, YCbCr 4:2:0, baseline, quality 85, JFIF only, no restart markers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Profile {
    /// Standard (not optimized) Huffman tables.
    #[default]
    A,
    /// Optimized Huffman tables.
    B,
}

impl Profile {
    pub fn label(self) -> &'static str {
        match self {
            Profile::A => "profile A (standard Huffman tables)",
            Profile::B => "profile B (optimized Huffman tables)",
        }
    }
}

/// Quality of covers written to the iPod.
pub const COVER_QUALITY: u8 = 85;

/// What was done to make the cover, for the preview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverMade {
    pub from: (u32, u32),
    /// The picture was not square and was cropped around the centre.
    pub cropped: bool,
    pub scaled: bool,
}

/// What [`make_cover`] would do to an image of this size, in words.
pub fn describe_change(from: (u32, u32)) -> String {
    let mut parts = Vec::new();
    if from.0 != from.1 {
        let side = from.0.min(from.1);
        parts.push(format!("cropped around the centre to {side}\u{d7}{side}"));
    }
    if from.0.min(from.1) != MAX_SIDE {
        parts.push(format!("scaled to {MAX_SIDE}\u{d7}{MAX_SIDE}"));
    }
    if parts.is_empty() {
        "re-encoded".into()
    } else {
        parts.join(", ")
    }
}

/// Converts any JPEG or PNG into an iPod cover (profile A).
pub fn to_ipod_jpeg(data: &[u8]) -> Result<Vec<u8>> {
    make_cover(data, Profile::A).map(|(jpeg, _)| jpeg)
}

/// Makes the cover for the iPod: centre-cropped to a square, 320x320, sRGB YCbCr 4:2:0 baseline
/// at quality 85, JFIF only, no restart markers; Huffman tables as the profile says.
pub fn make_cover(data: &[u8], profile: Profile) -> Result<(Vec<u8>, CoverMade)> {
    let img = image::load_from_memory(data).map_err(|e| format!("Unreadable image: {e}"))?;
    let from = (img.width(), img.height());
    let rgb = flatten(&img);
    let side = rgb.width().min(rgb.height());
    if side == 0 {
        return Err("Image has an unusable size".into());
    }
    let cropped = rgb.width() != rgb.height();
    let square = if cropped {
        let x = (rgb.width() - side) / 2;
        let y = (rgb.height() - side) / 2;
        image::imageops::crop_imm(&rgb, x, y, side, side).to_image()
    } else {
        rgb
    };
    let scaled = side != MAX_SIDE;
    let square = if scaled {
        image::imageops::resize(&square, MAX_SIDE, MAX_SIDE, FilterType::Lanczos3)
    } else {
        square
    };
    let mut out = Vec::new();
    let mut encoder = Encoder::new(&mut out, COVER_QUALITY);
    encoder.set_sampling_factor(SamplingFactor::R_4_2_0);
    encoder.set_progressive(false);
    encoder.set_optimized_huffman_tables(profile == Profile::B);
    encoder
        .encode(
            square.as_raw(),
            MAX_SIDE as u16,
            MAX_SIDE as u16,
            ColorType::Rgb,
        )
        .map_err(|e| format!("Could not write JPEG: {e}"))?;
    Ok((
        out,
        CoverMade {
            from,
            cropped,
            scaled,
        },
    ))
}

/// Small JPEG for previews in the GUI.
pub fn thumbnail(data: &[u8], side: u32) -> Result<Vec<u8>> {
    encode(data, side, 82)
}

fn encode(data: &[u8], side: u32, quality: u8) -> Result<Vec<u8>> {
    let img = image::load_from_memory(data).map_err(|e| format!("Unreadable image: {e}"))?;
    let img = if img.width() > side || img.height() > side {
        let (w, h) = fit(img.width(), img.height(), side);
        image::DynamicImage::ImageRgba8(image::imageops::resize(&img, w, h, FilterType::Lanczos3))
    } else {
        img
    };
    let rgb = flatten(&img);
    let (w, h) = (rgb.width(), rgb.height());
    if w == 0 || h == 0 || w > u16::MAX as u32 || h > u16::MAX as u32 {
        return Err("Image has an unusable size".into());
    }
    let mut out = Vec::new();
    let mut encoder = Encoder::new(&mut out, quality);
    encoder.set_sampling_factor(SamplingFactor::R_4_2_0);
    encoder.set_progressive(false);
    encoder
        .encode(rgb.as_raw(), w as u16, h as u16, ColorType::Rgb)
        .map_err(|e| format!("Could not write JPEG: {e}"))?;
    Ok(out)
}

/// Transparent PNG covers go onto white, as on a printed sleeve.
fn flatten(img: &image::DynamicImage) -> image::RgbImage {
    let rgba = img.to_rgba8();
    let mut rgb = image::RgbImage::new(rgba.width(), rgba.height());
    for (x, y, p) in rgba.enumerate_pixels() {
        let a = p[3] as u32;
        let mix = |c: u8| ((c as u32 * a + 255 * (255 - a)) / 255) as u8;
        rgb.put_pixel(x, y, image::Rgb([mix(p[0]), mix(p[1]), mix(p[2])]));
    }
    rgb
}

fn fit(w: u32, h: u32, side: u32) -> (u32, u32) {
    if w >= h {
        (side, ((h as u64 * side as u64) / w as u64).max(1) as u32)
    } else {
        (((w as u64 * side as u64) / h as u64).max(1) as u32, side)
    }
}

/// What a JPEG file looks like inside, read from its markers.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct JpegFacts {
    pub baseline: bool,
    pub progressive: bool,
    pub width: u32,
    pub height: u32,
    /// Sampling factors per component as (horizontal, vertical).
    pub sampling: Vec<(u8, u8)>,
    pub exif: bool,
    pub icc: bool,
    /// Bits per sample from the frame header.
    #[serde(default)]
    pub precision: u8,
    /// Arithmetic coding (SOF9 and up, or a conditioning table).
    #[serde(default)]
    pub arithmetic: bool,
    /// A restart interval is set (DRI).
    #[serde(default)]
    pub restart: bool,
    /// Application segments other than JFIF (APP0), such as APP1 (EXIF, XMP), APP2 (ICC), APP13.
    #[serde(default)]
    pub extra_app: Vec<u8>,
    #[serde(default)]
    pub jfif: bool,
}

impl JpegFacts {
    pub fn is_420(&self) -> bool {
        self.sampling.len() == 3
            && self.sampling[0] == (2, 2)
            && self.sampling[1] == (1, 1)
            && self.sampling[2] == (1, 1)
    }

    /// "4:2:0", "4:4:4", "4:2:2", "4:4:0", "grayscale", "CMYK" or the raw factors.
    pub fn chroma(&self) -> String {
        match self.sampling.as_slice() {
            [_] => "grayscale".into(),
            [(2, 2), (1, 1), (1, 1)] => "4:2:0".into(),
            [(1, 1), (1, 1), (1, 1)] => "4:4:4".into(),
            [(2, 1), (1, 1), (1, 1)] => "4:2:2".into(),
            [(1, 2), (1, 1), (1, 1)] => "4:4:0".into(),
            [(4, 1), (1, 1), (1, 1)] => "4:1:1".into(),
            [_, _, _, _] => "CMYK".into(),
            other => other
                .iter()
                .map(|(h, v)| format!("{h}x{v}"))
                .collect::<Vec<_>>()
                .join(","),
        }
    }

    /// The sampling factors the way tools print them: "2x2,1x1,1x1".
    pub fn sampling_text(&self) -> String {
        self.sampling
            .iter()
            .map(|(h, v)| format!("{h}x{v}"))
            .collect::<Vec<_>>()
            .join(",")
    }

    /// Which known requirements this JPEG breaks; empty when it meets all of them.
    pub fn reasons(&self) -> Vec<CoverReason> {
        let mut out = Vec::new();
        if self.arithmetic {
            out.push(CoverReason::new("arithmetic", "arithmetic coding"));
        }
        if self.progressive {
            out.push(CoverReason::new("progressive", "progressive"));
        } else if !self.baseline && !self.arithmetic {
            out.push(CoverReason::new("not-baseline", "not baseline"));
        }
        match self.sampling.len() {
            1 => out.push(CoverReason::new("grayscale", "grayscale")),
            4 => out.push(CoverReason::new("cmyk", "CMYK")),
            3 if !self.is_420() => out.push(CoverReason::new(
                "chroma",
                format!("{} chroma", self.chroma()),
            )),
            3 => {}
            _ => out.push(CoverReason::new("components", "unusual colour components")),
        }
        if self.precision != 0 && self.precision != 8 {
            out.push(CoverReason::new(
                "precision",
                format!("{}-bit samples", self.precision),
            ));
        }
        if self.width != MAX_SIDE || self.height != MAX_SIDE {
            let text = if self.width != self.height {
                format!("not square ({}\u{d7}{})", self.width, self.height)
            } else {
                format!(
                    "not {MAX_SIDE}\u{d7}{MAX_SIDE} ({}\u{d7}{})",
                    self.width, self.height
                )
            };
            out.push(CoverReason::new(
                if self.width != self.height {
                    "not-square"
                } else {
                    "size"
                },
                text,
            ));
        }
        if self.restart {
            out.push(CoverReason::new("restart", "restart markers"));
        }
        if !self.extra_app.is_empty() {
            let kinds = if self.exif {
                "EXIF"
            } else if self.icc {
                "ICC profile"
            } else {
                "APP segments"
            };
            out.push(CoverReason::new(
                "metadata",
                format!("extra metadata ({kinds})"),
            ));
        }
        out
    }

    /// Whether the file meets every known requirement.
    pub fn ipod_safe(&self) -> bool {
        self.reasons().is_empty()
    }
}

/// Reads the markers of a JPEG up to the first scan.
pub fn inspect_jpeg(data: &[u8]) -> Option<JpegFacts> {
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 {
        return None;
    }
    let mut facts = JpegFacts::default();
    let mut i = 2;
    while i + 4 <= data.len() {
        if data[i] != 0xFF {
            return None;
        }
        let marker = data[i + 1];
        if marker == 0xFF {
            i += 1;
            continue;
        }
        if marker == 0xD9 || marker == 0xDA {
            break;
        }
        let len = u16::from_be_bytes([data[i + 2], data[i + 3]]) as usize;
        let body = data.get(i + 4..i + 2 + len)?;
        match marker {
            // Frame headers: SOF0..SOF15 except DHT (C4), JPG (C8) and DAC (CC).
            0xC0..=0xCF if !matches!(marker, 0xC4 | 0xC8 | 0xCC) => {
                facts.baseline = marker == 0xC0;
                facts.progressive = matches!(marker, 0xC2 | 0xC6 | 0xCA | 0xCE);
                facts.arithmetic = facts.arithmetic || marker >= 0xC9;
                facts.precision = *body.first()?;
                facts.height = u16::from_be_bytes([*body.get(1)?, *body.get(2)?]) as u32;
                facts.width = u16::from_be_bytes([*body.get(3)?, *body.get(4)?]) as u32;
                let count = *body.get(5)? as usize;
                for c in 0..count {
                    let s = *body.get(6 + c * 3 + 1)?;
                    facts.sampling.push((s >> 4, s & 0x0F));
                }
            }
            0xCC => facts.arithmetic = true,
            0xDD => facts.restart = body.len() >= 2 && u16::from_be_bytes([body[0], body[1]]) > 0,
            0xE0 if body.starts_with(b"JFIF\0") => facts.jfif = true,
            0xE0..=0xEF => {
                facts.extra_app.push(marker & 0x0F);
                if marker == 0xE1 && body.starts_with(b"Exif\0") {
                    facts.exif = true;
                }
                if marker == 0xE2 && body.starts_with(b"ICC_PROFILE\0") {
                    facts.icc = true;
                }
            }
            _ => {}
        }
        i += 2 + len;
    }
    (facts.width > 0).then_some(facts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let img = image::RgbaImage::from_fn(w, h, |x, y| {
            image::Rgba([(x % 256) as u8, (y % 256) as u8, 128, 255])
        });
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    /// A JPEG made with the given settings, for the checks below.
    fn jpeg(
        w: u16,
        h: u16,
        set: impl FnOnce(&mut Encoder<&mut Vec<u8>>),
        color: ColorType,
    ) -> Vec<u8> {
        let channels = match color {
            ColorType::Luma => 1,
            ColorType::Cmyk | ColorType::CmykAsYcck | ColorType::Ycck => 4,
            _ => 3,
        };
        let pixels: Vec<u8> = (0..w as usize * h as usize * channels)
            .map(|i| (i % 253) as u8)
            .collect();
        let mut out = Vec::new();
        let mut enc = Encoder::new(&mut out, 85);
        set(&mut enc);
        enc.encode(&pixels, w, h, color).unwrap();
        out
    }

    fn codes(data: &[u8]) -> Vec<String> {
        cover_reasons(data).into_iter().map(|r| r.code).collect()
    }

    fn with_segment(data: &[u8], marker: u8, body: &[u8]) -> Vec<u8> {
        let mut out = data[..2].to_vec();
        out.extend([0xFF, marker]);
        out.extend(((body.len() + 2) as u16).to_be_bytes());
        out.extend(body);
        out.extend(&data[2..]);
        out
    }

    #[test]
    fn large_png_becomes_a_square_baseline_420_jpeg_of_320() {
        let (out, made) = make_cover(&png(1200, 900), Profile::A).unwrap();
        let facts = inspect_jpeg(&out).unwrap();
        assert!(facts.baseline && !facts.progressive && facts.jfif);
        assert_eq!((facts.width, facts.height), (320, 320));
        assert_eq!(facts.sampling_text(), "2x2,1x1,1x1");
        assert!(!facts.exif && !facts.icc && !facts.restart && facts.extra_app.is_empty());
        assert!(facts.ipod_safe());
        assert!(made.cropped && made.scaled && made.from == (1200, 900));
        assert_eq!(
            describe_change((1200, 900)),
            "cropped around the centre to 900\u{d7}900, scaled to 320\u{d7}320"
        );
    }

    #[test]
    fn small_images_are_scaled_up_to_320() {
        let facts = inspect_jpeg(&to_ipod_jpeg(&png(200, 200)).unwrap()).unwrap();
        assert_eq!((facts.width, facts.height), (320, 320));
    }

    #[test]
    fn profile_a_and_b_both_pass_the_check_and_differ_in_the_tables() {
        let source = png(640, 640);
        let (a, _) = make_cover(&source, Profile::A).unwrap();
        let (b, _) = make_cover(&source, Profile::B).unwrap();
        assert!(
            shows_well(&a) && shows_well(&b),
            "{:?} {:?}",
            cover_reasons(&a),
            cover_reasons(&b)
        );
        assert_ne!(a, b, "optimized tables change the file");
        assert!(b.len() <= a.len(), "optimized tables are never larger");
    }

    #[test]
    fn a_320_square_baseline_420_jpeg_is_fine() {
        let good = jpeg(
            320,
            320,
            |e| e.set_sampling_factor(SamplingFactor::R_4_2_0),
            ColorType::Rgb,
        );
        assert!(shows_well(&good), "{:?}", cover_reasons(&good));
    }

    #[test]
    fn other_chroma_subsampling_is_reported() {
        for (factor, code_text) in [
            (SamplingFactor::R_4_4_4, "4:4:4 chroma"),
            (SamplingFactor::R_4_2_2, "4:2:2 chroma"),
            (SamplingFactor::R_4_4_0, "4:4:0 chroma"),
        ] {
            let data = jpeg(320, 320, |e| e.set_sampling_factor(factor), ColorType::Rgb);
            let reasons = cover_reasons(&data);
            assert_eq!(reasons.len(), 1, "{reasons:?}");
            assert_eq!(
                (reasons[0].code.as_str(), reasons[0].text.as_str()),
                ("chroma", code_text)
            );
        }
    }

    #[test]
    fn progressive_grayscale_and_cmyk_are_reported() {
        let progressive = jpeg(
            320,
            320,
            |e| {
                e.set_sampling_factor(SamplingFactor::R_4_2_0);
                e.set_progressive(true);
            },
            ColorType::Rgb,
        );
        assert_eq!(codes(&progressive), ["progressive"]);
        let gray = jpeg(320, 320, |_| {}, ColorType::Luma);
        assert_eq!(codes(&gray), ["grayscale"]);
        let cmyk = jpeg(320, 320, |_| {}, ColorType::Cmyk);
        assert!(
            codes(&cmyk).contains(&"cmyk".to_string()),
            "{:?}",
            codes(&cmyk)
        );
    }

    #[test]
    fn the_wrong_size_and_shape_are_reported() {
        let sampling =
            |e: &mut Encoder<&mut Vec<u8>>| e.set_sampling_factor(SamplingFactor::R_4_2_0);
        assert_eq!(codes(&jpeg(300, 300, sampling, ColorType::Rgb)), ["size"]);
        assert_eq!(codes(&jpeg(640, 640, sampling, ColorType::Rgb)), ["size"]);
        let rect = cover_reasons(&jpeg(320, 240, sampling, ColorType::Rgb));
        assert_eq!(rect[0].code, "not-square");
        assert_eq!(rect[0].text, "not square (320\u{d7}240)");
        // PNG: only the size is checked.
        assert!(shows_well(&png(320, 320)));
        assert_eq!(codes(&png(500, 500)), ["size"]);
    }

    #[test]
    fn restart_markers_and_extra_metadata_are_reported() {
        let base = jpeg(
            320,
            320,
            |e| {
                e.set_sampling_factor(SamplingFactor::R_4_2_0);
                e.set_restart_interval(4);
            },
            ColorType::Rgb,
        );
        assert_eq!(codes(&base), ["restart"]);
        let clean = jpeg(
            320,
            320,
            |e| e.set_sampling_factor(SamplingFactor::R_4_2_0),
            ColorType::Rgb,
        );
        let exif = with_segment(&clean, 0xE1, b"Exif\0\0abcd");
        assert_eq!(cover_reasons(&exif)[0].text, "extra metadata (EXIF)");
        let icc = with_segment(&clean, 0xE2, b"ICC_PROFILE\0\x01\x01data");
        assert_eq!(cover_reasons(&icc)[0].text, "extra metadata (ICC profile)");
        let other = with_segment(&clean, 0xED, b"Photoshop 3.0\0");
        assert_eq!(codes(&other), ["metadata"]);
    }

    #[test]
    fn arithmetic_coding_and_non_8_bit_frames_are_reported() {
        let clean = jpeg(
            320,
            320,
            |e| e.set_sampling_factor(SamplingFactor::R_4_2_0),
            ColorType::Rgb,
        );
        // Turn SOF0 into SOF9 (arithmetic, sequential): only the marker byte changes.
        let at = clean.windows(2).position(|w| w == [0xFF, 0xC0]).unwrap();
        let mut arithmetic = clean.clone();
        arithmetic[at + 1] = 0xC9;
        assert!(codes(&arithmetic).contains(&"arithmetic".to_string()));
        // 12-bit precision field.
        let mut twelve = clean.clone();
        twelve[at + 4] = 12;
        assert_eq!(codes(&twelve), ["precision"]);
    }

    #[test]
    fn rejects_non_images() {
        assert!(to_ipod_jpeg(b"not an image").is_err());
        assert!(inspect_jpeg(b"nope").is_none());
        assert_eq!(codes(b"nope"), ["unreadable"]);
    }

    #[test]
    fn portrait_fits_in_the_box() {
        assert_eq!(fit(500, 1000, 320), (160, 320));
    }
}
