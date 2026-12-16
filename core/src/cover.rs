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

/// Whether Folder Sync shows a cover file well: a PNG, or a baseline JPEG of at most
/// 320x320. It decodes a progressive JPEG at an eighth of its size, so it shows blurred.
pub fn shows_well(data: &[u8]) -> bool {
    data.starts_with(b"\x89PNG\r\n\x1a\n") || inspect_jpeg(data).is_some_and(|f| f.ipod_safe())
}

/// Converts any JPEG or PNG into an iPod-safe cover.
pub fn to_ipod_jpeg(data: &[u8]) -> Result<Vec<u8>> {
    encode(data, MAX_SIDE, 90)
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
}

impl JpegFacts {
    pub fn is_420(&self) -> bool {
        self.sampling.len() == 3
            && self.sampling[0] == (2, 2)
            && self.sampling[1] == (1, 1)
            && self.sampling[2] == (1, 1)
    }

    /// Whether Folder Sync can show this cover without trouble.
    pub fn ipod_safe(&self) -> bool {
        self.baseline && !self.progressive && self.width <= MAX_SIDE && self.height <= MAX_SIDE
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
            0xC0..=0xC2 => {
                facts.baseline = marker == 0xC0;
                facts.progressive = marker == 0xC2;
                facts.height = u16::from_be_bytes([body[1], body[2]]) as u32;
                facts.width = u16::from_be_bytes([body[3], body[4]]) as u32;
                let count = body[5] as usize;
                for c in 0..count {
                    let s = *body.get(6 + c * 3 + 1)?;
                    facts.sampling.push((s >> 4, s & 0x0F));
                }
            }
            0xE1 if body.starts_with(b"Exif\0") => facts.exif = true,
            0xE2 if body.starts_with(b"ICC_PROFILE\0") => facts.icc = true,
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

    #[test]
    fn large_png_becomes_baseline_420_jpeg_of_320() {
        let jpeg = to_ipod_jpeg(&png(1200, 900)).unwrap();
        let facts = inspect_jpeg(&jpeg).unwrap();
        assert!(facts.baseline && !facts.progressive);
        assert_eq!((facts.width, facts.height), (320, 240));
        assert!(facts.is_420(), "{:?}", facts.sampling);
        assert!(!facts.exif && !facts.icc);
        assert!(facts.ipod_safe());
    }

    #[test]
    fn small_images_keep_their_size() {
        let facts = inspect_jpeg(&to_ipod_jpeg(&png(200, 200)).unwrap()).unwrap();
        assert_eq!((facts.width, facts.height), (200, 200));
    }

    #[test]
    fn portrait_fits_in_the_box() {
        assert_eq!(fit(500, 1000, 320), (160, 320));
    }

    #[test]
    fn rejects_non_images() {
        assert!(to_ipod_jpeg(b"not an image").is_err());
        assert!(inspect_jpeg(b"nope").is_none());
    }
}
