//! Reading tags, audio properties and embedded pictures with lofty.

use crate::playback;
use crate::Result;
use lofty::file::FileType;
use lofty::picture::PictureType;
use lofty::prelude::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// File extensions PodSync treats as music: the ones Folder Sync imports.
pub const MUSIC_EXTENSIONS: &[&str] = crate::playback::FOLDER_SYNC_EXTENSIONS;

/// The FAT32 limit for one file.
pub const FAT32_MAX_FILE: u64 = 4 * 1024 * 1024 * 1024 - 1;

pub fn is_music(path: &Path) -> bool {
    let hidden = path
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with("._") || n.starts_with('.'));
    !hidden
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| MUSIC_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PictureInfo {
    pub front: bool,
    pub mime: String,
    pub bytes: usize,
    /// Short content hash, used to spot tracks of one folder with different covers.
    pub hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct TrackInfo {
    pub path: PathBuf,
    pub file_name: String,
    pub size: u64,
    pub modified: i64,
    pub format: String,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub compilation: bool,
    pub track: Option<u32>,
    pub disc: Option<u32>,
    pub year: Option<String>,
    pub genre: Option<String>,
    pub duration_ms: u64,
    pub sample_rate: Option<u32>,
    pub bit_depth: Option<u8>,
    pub channels: Option<u8>,
    /// Bitrate in kbit/s, as far as the file says (lossy formats mostly).
    #[serde(default)]
    pub bitrate: Option<u32>,
    pub pictures: Vec<PictureInfo>,
    /// Track and disc number read from the file name, when the album's tags lack them and the
    /// names give a clear order. Set when the album is built; never written by itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_track: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_disc: Option<u32>,
    /// Source tracks: the song is already on the iPod.
    #[serde(default)]
    pub on_ipod: bool,
    /// The RepriseOS format extension that plays the file, by catalog id; None for Apple's own.
    #[serde(default)]
    pub needs: Option<String>,
    /// What the format extension refuses or converts, from the file's headers.
    #[serde(default)]
    pub codec_problems: Vec<TrackProblem>,
}

impl TrackInfo {
    /// Title shown when the TITLE tag is missing: the file name without extension.
    pub fn display_title(&self) -> String {
        self.title.clone().unwrap_or_else(|| {
            Path::new(&self.file_name)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
    }

    /// What Folder Sync uses as the album artist: ALBUMARTIST, else ARTIST.
    pub fn effective_album_artist(&self) -> String {
        self.album_artist
            .clone()
            .or_else(|| self.artist.clone())
            .unwrap_or_default()
    }

    pub fn front_picture(&self) -> Option<&PictureInfo> {
        self.pictures
            .iter()
            .find(|p| p.front)
            .or_else(|| self.pictures.first())
    }
}

pub(crate) fn modified_secs(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn clean(value: Option<std::borrow::Cow<'_, str>>) -> Option<String> {
    value
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn flag(value: Option<&str>) -> bool {
    matches!(
        value.map(|v| v.trim().to_ascii_lowercase()).as_deref(),
        Some("1" | "true" | "yes")
    )
}

fn format_name(file_type: FileType, path: &Path) -> String {
    match file_type {
        FileType::Flac => "FLAC".into(),
        FileType::Mpeg => "MP3".into(),
        FileType::Mp4 => "M4A".into(),
        FileType::Aac => "AAC".into(),
        FileType::Opus => "Opus".into(),
        FileType::Vorbis => "Vorbis".into(),
        FileType::Speex => "Speex".into(),
        FileType::WavPack => "WavPack".into(),
        FileType::Wav => "WAV".into(),
        FileType::Aiff => "AIFF".into(),
        _ => path
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_uppercase())
            .unwrap_or_default(),
    }
}

/// Opens a music file with lofty, telling the format from its contents.
/// lofty knows no `.oga`, and it takes every `.ogg` for Vorbis, while Folder
/// Sync also imports `.oga` files and Opus in `.ogg`.
pub fn open(path: &Path) -> Result<lofty::file::TaggedFile> {
    let failed = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    lofty::probe::Probe::open(crate::paths::long(path))
        .map_err(|e| failed(&e))?
        .guess_file_type()
        .map_err(|e| failed(&e))?
        .read()
        .map_err(|e| failed(&e))
}

/// Every embedded picture of a file. lofty leaves APE pictures (WavPack) out
/// of its generic tag and keeps them as binary "Cover Art (…)" items, so those
/// are decoded here.
fn pictures(tagged: &lofty::file::TaggedFile) -> Vec<lofty::picture::Picture> {
    let mut found = Vec::new();
    for tag in tagged.tags() {
        found.extend(tag.pictures().iter().cloned());
        if tag.tag_type() == lofty::tag::TagType::Ape && tag.pictures().is_empty() {
            let ape = lofty::ape::ApeTag::from(tag.clone());
            for item in &ape {
                let lofty::tag::ItemValue::Binary(bytes) = item.value() else {
                    continue;
                };
                let is_picture = lofty::ape::APE_PICTURE_TYPES
                    .iter()
                    .any(|k| k.eq_ignore_ascii_case(item.key()));
                if is_picture {
                    if let Ok(picture) = lofty::picture::Picture::from_ape_bytes(item.key(), bytes)
                    {
                        found.push(picture);
                    }
                }
            }
        }
    }
    found
}

pub fn picture_hash(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    digest[..8].iter().map(|b| format!("{b:02x}")).collect()
}

/// Reads one music file. Tag problems are not fatal: a file with no tags
/// still gets its size and file name.
pub fn read_track(path: &Path) -> Result<TrackInfo> {
    let meta = std::fs::metadata(path).map_err(|e| crate::io_err(path.display(), e))?;
    let tagged = open(path)?;
    let props = tagged.properties();
    let mut info = TrackInfo {
        path: path.to_path_buf(),
        file_name: path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        size: meta.len(),
        modified: modified_secs(&meta),
        format: format_name(tagged.file_type(), path),
        duration_ms: props.duration().as_millis() as u64,
        sample_rate: props.sample_rate(),
        bit_depth: props.bit_depth(),
        channels: props.channels(),
        bitrate: props.audio_bitrate().or(props.overall_bitrate()),
        ..Default::default()
    };
    if tagged.file_type() == FileType::Mp4 {
        // ALAC reports a bit depth; AAC does not.
        info.format = if props.bit_depth().is_some() {
            "ALAC"
        } else {
            "AAC"
        }
        .into();
    }
    let facts = playback::facts(
        path,
        tagged.file_type(),
        props.channels().unwrap_or(0),
        props.sample_rate().unwrap_or(0),
        props.bit_depth().unwrap_or(0),
    );
    // The headers as the extensions read them win over lofty's summary.
    if facts.rate > 0 {
        info.sample_rate = Some(facts.rate);
    }
    if facts.bits > 0 {
        info.bit_depth = Some(facts.bits);
    }
    if facts.channels > 0 {
        info.channels = Some(facts.channels);
    }
    let assessed = playback::assess(&facts);
    info.needs = assessed.needs.map(str::to_string);
    info.codec_problems = assessed.problems;
    if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
        info.title = clean(tag.title());
        info.artist = clean(tag.artist());
        info.album = clean(tag.album());
        info.album_artist = tag
            .get_string(ItemKey::AlbumArtist)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        info.compilation = flag(tag.get_string(ItemKey::FlagCompilation));
        info.track = tag.track();
        info.disc = tag.disk();
        info.genre = clean(tag.genre());
        info.year = tag
            .get_string(ItemKey::Year)
            .or_else(|| tag.get_string(ItemKey::RecordingDate))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
    }
    for picture in pictures(&tagged) {
        info.pictures.push(PictureInfo {
            front: picture.pic_type() == PictureType::CoverFront,
            mime: picture
                .mime_type()
                .map(|m| m.as_str().to_string())
                .unwrap_or_default(),
            bytes: picture.data().len(),
            hash: picture_hash(picture.data()),
        });
    }
    Ok(info)
}

/// The raw bytes of the preferred embedded picture: the front cover, else the first one.
pub fn embedded_picture(path: &Path) -> Result<Option<Vec<u8>>> {
    let tagged = open(path)?;
    let mut first: Option<Vec<u8>> = None;
    for picture in pictures(&tagged) {
        if picture.pic_type() == PictureType::CoverFront {
            return Ok(Some(picture.data().to_vec()));
        }
        if first.is_none() {
            first = Some(picture.data().to_vec());
        }
    }
    Ok(first)
}

/// What a file is, always with its quality: "FLAC · 16-bit · 44.1 kHz" for lossless formats,
/// "MP3 · 320 kbps" for lossy ones. What is not known is left out; the format is always there.
pub fn quality_label(track: &TrackInfo) -> String {
    let format = if track.format.is_empty() {
        "Audio"
    } else {
        track.format.as_str()
    };
    let mut parts = vec![format.to_string()];
    let lossy = matches!(format, "MP3" | "AAC" | "Opus" | "Vorbis" | "Speex");
    if lossy {
        match track.bitrate.filter(|b| *b > 0) {
            Some(kbps) => parts.push(format!("{kbps} kbps")),
            None => {
                if let Some(rate) = track.sample_rate {
                    parts.push(format!("{} kHz", crate::convert::khz(rate)));
                }
            }
        }
    } else {
        if let Some(bits) = track.bit_depth.filter(|b| *b > 0) {
            parts.push(format!("{bits}-bit"));
        }
        if let Some(rate) = track.sample_rate {
            parts.push(format!("{} kHz", crate::convert::khz(rate)));
        }
    }
    parts.join(" · ")
}

/// Problems the RepriseOS format extensions and FAT32 have with a file.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum TrackProblem {
    /// More than two channels: the iPod skips the file.
    TooManyChannels,
    /// Above the format's highest rate: the iPod skips the file.
    SampleRateTooHigh { max: u32 },
    /// Below 8 kHz: the iPod skips the file.
    SampleRateTooLow,
    /// Something else the format extension refuses.
    Unplayable { reason: String },
    /// Above 48 kHz, above 16-bit or floating point: converted on the iPod, which costs battery.
    Converted,
    /// Above FAT32's 4 GiB limit.
    TooLarge,
    /// No ALBUM tag: lands in "Unknown Album".
    NoAlbum,
}

impl TrackProblem {
    /// Whether the iPod (or FAT32) cannot use the file at all.
    pub fn skips(&self) -> bool {
        !matches!(self, Self::Converted | Self::NoAlbum)
    }

    pub fn message(&self) -> String {
        match self {
            Self::TooManyChannels => "More than 2 channels: the iPod skips this file.".into(),
            Self::SampleRateTooHigh { max } => {
                format!("Above {} kHz: the iPod skips this file.", max / 1000)
            }
            Self::SampleRateTooLow => "Below 8 kHz: the iPod skips this file.".into(),
            Self::Unplayable { reason } => format!("{reason}: the iPod skips this file."),
            Self::Converted => "Above 48 kHz, above 16-bit or floating point: the iPod converts it while playing, which uses more battery.".into(),
            Self::TooLarge => "Larger than 4 GiB: does not fit on FAT32.".into(),
            Self::NoAlbum => "No ALBUM tag: it goes into \"Unknown Album\".".into(),
        }
    }
}

/// The problems of a track: its format's, then FAT32's and the tags'.
pub fn track_problems(track: &TrackInfo) -> Vec<TrackProblem> {
    let mut out = track.codec_problems.clone();
    if track.size > FAT32_MAX_FILE {
        out.push(TrackProblem::TooLarge);
    }
    if track.album.is_none() {
        out.push(TrackProblem::NoAlbum);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fat32_and_tag_problems_follow_the_format_problems() {
        let mut big = TrackInfo {
            size: FAT32_MAX_FILE + 1,
            codec_problems: vec![TrackProblem::Converted],
            ..Default::default()
        };
        assert_eq!(
            track_problems(&big),
            vec![
                TrackProblem::Converted,
                TrackProblem::TooLarge,
                TrackProblem::NoAlbum
            ]
        );
        big.album = Some("A".into());
        big.size = 1;
        assert_eq!(track_problems(&big), vec![TrackProblem::Converted]);
    }

    #[test]
    fn the_quality_is_always_shown_in_full() {
        let flac = TrackInfo {
            format: "FLAC".into(),
            bit_depth: Some(16),
            sample_rate: Some(44_100),
            ..Default::default()
        };
        assert_eq!(quality_label(&flac), "FLAC · 16-bit · 44.1 kHz");
        let hires = TrackInfo {
            format: "FLAC".into(),
            bit_depth: Some(24),
            sample_rate: Some(192_000),
            ..Default::default()
        };
        assert_eq!(quality_label(&hires), "FLAC · 24-bit · 192 kHz");
        let mp3 = TrackInfo {
            format: "MP3".into(),
            bitrate: Some(320),
            sample_rate: Some(44_100),
            ..Default::default()
        };
        assert_eq!(quality_label(&mp3), "MP3 · 320 kbps");
        let opus = TrackInfo {
            format: "Opus".into(),
            bitrate: Some(128),
            bit_depth: Some(16),
            ..Default::default()
        };
        assert_eq!(quality_label(&opus), "Opus · 128 kbps");
        let unknown_rate = TrackInfo {
            format: "AAC".into(),
            sample_rate: Some(44_100),
            ..Default::default()
        };
        assert_eq!(quality_label(&unknown_rate), "AAC · 44.1 kHz");
        let nothing = TrackInfo {
            format: "MP3".into(),
            ..Default::default()
        };
        assert_eq!(quality_label(&nothing), "MP3");
        assert_eq!(quality_label(&TrackInfo::default()), "Audio");
    }

    #[test]
    fn music_extensions_are_folder_syncs() {
        for name in [
            "/a/b.FLAC",
            "b.m4a",
            "b.m4b",
            "b.mp4",
            "b.opus",
            "b.ogg",
            "b.oga",
            "b.wv",
            "b.wav",
            "b.aif",
            "b.aiff",
            "b.aifc",
            "b.afc",
            "b.mp3",
        ] {
            assert!(is_music(Path::new(name)), "{name}");
        }
        assert!(!is_music(Path::new("._b.flac")));
        assert!(!is_music(Path::new("cover.jpg")));
        assert!(
            !is_music(Path::new("b.aac")),
            "Folder Sync does not import .aac"
        );
        assert!(!is_music(Path::new("b.ape")));
    }
}
