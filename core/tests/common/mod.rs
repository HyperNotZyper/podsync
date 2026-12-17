//! Test fixtures: short silent FLACs with tags and covers, and a fake iPod.
#![allow(dead_code)]

use lofty::config::WriteOptions;
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::prelude::*;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub mod audio;
pub mod formats;

fn crc8(data: &[u8]) -> u8 {
    let mut crc = 0u8;
    for &b in data {
        crc ^= b;
        for _ in 0..8 {
            crc = if crc & 0x80 != 0 {
                (crc << 1) ^ 0x07
            } else {
                crc << 1
            };
        }
    }
    crc
}

fn crc16(data: &[u8]) -> u16 {
    let mut crc = 0u16;
    for &b in data {
        crc ^= (b as u16) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x8005
            } else {
                crc << 1
            };
        }
    }
    crc
}

/// A valid FLAC of silence: STREAMINFO, an empty VORBIS_COMMENT and
/// `blocks` frames of 4096 samples with CONSTANT subframes.
pub fn silent_flac(rate: u32, bits: u8, channels: u8, blocks: u32) -> Vec<u8> {
    const BLOCK: u32 = 4096;
    let total = (BLOCK * blocks) as u64;
    let mut out = b"fLaC".to_vec();
    // STREAMINFO (type 0), 34 bytes.
    out.extend_from_slice(&[0x00, 0x00, 0x00, 34]);
    out.extend_from_slice(&(BLOCK as u16).to_be_bytes());
    out.extend_from_slice(&(BLOCK as u16).to_be_bytes());
    out.extend_from_slice(&[0; 6]); // frame sizes unknown
    let packed: u64 = ((rate as u64) << 44)
        | (((channels - 1) as u64) << 41)
        | (((bits - 1) as u64) << 36)
        | total;
    out.extend_from_slice(&packed.to_be_bytes());
    out.extend_from_slice(&[0; 16]); // MD5 unknown
                                     // VORBIS_COMMENT (type 4), last block.
    let vendor = b"podsync-tests";
    let mut vc = (vendor.len() as u32).to_le_bytes().to_vec();
    vc.extend_from_slice(vendor);
    vc.extend_from_slice(&0u32.to_le_bytes());
    out.push(0x80 | 4);
    out.extend_from_slice(&(vc.len() as u32).to_be_bytes()[1..]);
    out.extend_from_slice(&vc);
    for frame in 0..blocks {
        assert!(
            frame < 128,
            "frame numbers above 127 need longer UTF-8 coding"
        );
        let mut f = vec![0xFF, 0xF8, 0xC0, ((channels - 1) << 4), frame as u8];
        f.push(crc8(&f));
        for _ in 0..channels {
            f.push(0x00); // CONSTANT subframe
            f.extend(std::iter::repeat_n(0u8, bits as usize / 8));
        }
        let crc = crc16(&f);
        f.extend_from_slice(&crc.to_be_bytes());
        out.extend_from_slice(&f);
    }
    out
}

#[derive(Default, Clone)]
pub struct Tags<'a> {
    pub title: &'a str,
    pub artist: &'a str,
    pub album: Option<&'a str>,
    pub album_artist: Option<&'a str>,
    pub compilation: bool,
    pub track: u32,
    pub pictures: Vec<(PictureType, Vec<u8>)>,
}

/// Writes a tagged silent FLAC (CD quality unless the caller changes it).
pub fn flac(path: &Path, tags: Tags, rate: u32, bits: u8) -> PathBuf {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, silent_flac(rate, bits, 2, 3)).unwrap();
    tag(path, tags)
}

/// Writes the tags into a file of any format lofty reads.
pub fn tag(path: &Path, tags: Tags) -> PathBuf {
    let mut file = podsync_core::media::open(path).unwrap();
    let kind = file.primary_tag_type();
    if file.tag(kind).is_none() {
        file.insert_tag(lofty::tag::Tag::new(kind));
    }
    let tag = file.tag_mut(kind).unwrap();
    tag.set_title(tags.title.into());
    tag.set_artist(tags.artist.into());
    if let Some(a) = tags.album {
        tag.set_album(a.into());
    }
    if let Some(a) = tags.album_artist {
        tag.insert_text(ItemKey::AlbumArtist, a.into());
    }
    if tags.compilation {
        tag.insert_text(ItemKey::FlagCompilation, "1".into());
    }
    tag.set_track(tags.track);
    for (kind, data) in tags.pictures {
        let mime = if data.starts_with(b"\x89PNG") {
            MimeType::Png
        } else {
            MimeType::Jpeg
        };
        tag.push_picture(
            Picture::unchecked(data)
                .pic_type(kind)
                .mime_type(mime)
                .build(),
        );
    }
    // lofty's generic APE writer leaves pictures out; its own APE tag keeps them.
    if kind == lofty::tag::TagType::Ape {
        let ape = lofty::ape::ApeTag::from(file.tag(kind).unwrap().clone());
        ape.save_to_path(path, WriteOptions::default()).unwrap();
    } else {
        file.save_to_path(path, WriteOptions::default()).unwrap();
    }
    path.to_path_buf()
}

pub fn cd_flac(path: &Path, tags: Tags) -> PathBuf {
    flac(path, tags, 44_100, 16)
}

pub fn png(w: u32, h: u32, rgb: [u8; 3]) -> Vec<u8> {
    let img = image::RgbImage::from_pixel(w, h, image::Rgb(rgb));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// A large progressive JPEG, the kind that showed up broken on the iPod.
pub fn progressive_jpeg(w: u16, h: u16) -> Vec<u8> {
    let pixels: Vec<u8> = (0..w as usize * h as usize)
        .flat_map(|i| [(i % 251) as u8, (i % 241) as u8, 90])
        .collect();
    let mut out = Vec::new();
    let mut enc = jpeg_encoder::Encoder::new(&mut out, 85);
    enc.set_progressive(true);
    enc.encode(&pixels, w, h, jpeg_encoder::ColorType::Rgb)
        .unwrap();
    out
}

/// An iPod root with iPod_Control, the three extensions and an empty /Music.
pub fn fake_ipod(dir: &Path) -> PathBuf {
    let root = dir.join("IPOD");
    std::fs::create_dir_all(root.join("iPod_Control/Device")).unwrap();
    std::fs::create_dir_all(root.join("iPod_Control/iTunes")).unwrap();
    std::fs::create_dir_all(root.join("Reprise/Extensions")).unwrap();
    std::fs::create_dir_all(root.join("Music")).unwrap();
    for id in ["codec", "flac", "folder-sync"] {
        std::fs::write(root.join(format!("Reprise/Extensions/{id}.rvx")), b"RVX").unwrap();
    }
    root
}

/// Every file under a folder with its SHA-256, to compare trees.
pub fn snapshot(root: &Path) -> BTreeMap<String, String> {
    walkdir::WalkDir::new(root)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
        .map(|e| {
            let rel = podsync_core::paths::slashed(e.path().strip_prefix(root).unwrap());
            let hash = Sha256::digest(std::fs::read(e.path()).unwrap());
            (rel, hash.iter().map(|b| format!("{b:02x}")).collect::<String>())
        })
        .collect()
}

/// Splits a FLAC into (metadata block types, audio bytes), checking the
/// block chain by hand: exactly one block has the last flag, and the audio
/// starts with a frame sync code.
pub fn flac_layout(bytes: &[u8]) -> (Vec<u8>, Vec<u8>) {
    assert_eq!(&bytes[..4], b"fLaC");
    let mut i = 4;
    let mut types = Vec::new();
    loop {
        let header = bytes[i];
        let len = u32::from_be_bytes([0, bytes[i + 1], bytes[i + 2], bytes[i + 3]]) as usize;
        types.push(header & 0x7F);
        i += 4 + len;
        if header & 0x80 != 0 {
            break;
        }
        assert!(i < bytes.len(), "metadata runs past the end: no last block");
    }
    let audio = bytes[i..].to_vec();
    assert_eq!(
        &audio[..2],
        &[0xFF, 0xF8],
        "audio does not start with a frame"
    );
    (types, audio)
}
