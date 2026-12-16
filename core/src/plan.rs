//! The sync preview: what will be copied, which tags change and which
//! covers are made. Planning only reads; nothing is written.

use crate::cover;
use crate::library::{Album, IssueKind, Library, SongIndex};
use crate::media::track_problems;
use crate::sanitize::{album_folder, album_folder_with_artist, component, fit_path};
use crate::tags::TagEdit;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Room kept free on the iPod beyond the planned files.
pub const SPACE_MARGIN: u64 = 32 * 1024 * 1024;
/// A rough size for one cover.jpg in the space estimate.
const COVER_ESTIMATE: u64 = 40 * 1024;

/// Where an album's cover comes from.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum CoverSource {
    /// An image file (cover.jpg in the library, or one chosen by hand).
    File { path: PathBuf },
    /// The embedded picture of a track.
    Track { path: PathBuf },
}

impl CoverSource {
    pub fn describe(&self) -> String {
        match self {
            CoverSource::File { path } => format!("image {}", file_name(path)),
            CoverSource::Track { path } => format!("embedded in {}", file_name(path)),
        }
    }

    pub fn load(&self) -> crate::Result<Vec<u8>> {
        match self {
            CoverSource::File { path } => {
                std::fs::read(crate::paths::long(path)).map_err(|e| crate::io_err(path.display(), e))
            }
            CoverSource::Track { path } => crate::media::embedded_picture(path)?
                .ok_or_else(|| format!("{} has no embedded picture.", path.display())),
        }
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SyncOptions {
    /// Write a cover.jpg into each album folder.
    pub write_covers: bool,
    /// Replace a cover.jpg that is already on the iPod.
    pub overwrite_covers: bool,
    /// Covers chosen by hand, by album id.
    pub covers: HashMap<String, CoverSource>,
    /// Tag changes for the copies on the iPod, by source file.
    pub tag_edits: HashMap<PathBuf, TagEdit>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlannedCopy {
    pub source: PathBuf,
    pub dest: PathBuf,
    /// Path from the iPod root, as "/Music/Album/01 Song.flac".
    pub rel: String,
    pub size: u64,
    pub edit: Option<TagEdit>,
    pub tag_changes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlannedCover {
    pub dest: PathBuf,
    pub rel: String,
    pub source: CoverSource,
    pub description: String,
    pub replaces: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Skipped {
    pub source: PathBuf,
    pub rel: Option<String>,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlannedAlbum {
    pub album_id: String,
    pub title: String,
    pub artist: String,
    pub folder: String,
    pub new_folder: bool,
    pub copies: Vec<PlannedCopy>,
    pub cover: Option<PlannedCover>,
    pub skipped: Vec<Skipped>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SyncPlan {
    pub ipod_root: PathBuf,
    pub albums: Vec<PlannedAlbum>,
    pub copy_count: usize,
    pub bytes: u64,
    pub free: u64,
    pub enough_space: bool,
    pub cover_count: usize,
    pub tag_change_count: usize,
    pub skip_count: usize,
    pub warnings: Vec<String>,
}

/// Picks the cover for an album: the hand-picked one, an image next to the
/// music, else the first embedded front cover (any picture as a last resort).
pub fn default_cover(album: &Album) -> Option<CoverSource> {
    if let Some(path) = &album.cover_file {
        return Some(CoverSource::File { path: path.clone() });
    }
    let front = album
        .tracks
        .iter()
        .find(|t| t.pictures.iter().any(|p| p.front))
        .or_else(|| album.tracks.iter().find(|t| !t.pictures.is_empty()))?;
    Some(CoverSource::Track {
        path: front.path.clone(),
    })
}

/// Tracks folder names on the iPod, which FAT32 compares without case.
struct Folders {
    /// lower-case folder → album artist (lower-case) of what is there or planned.
    taken: HashMap<String, String>,
}

impl Folders {
    fn new(ipod: &Library) -> Self {
        let mut taken = HashMap::new();
        for album in &ipod.albums {
            if let Some(folder) = &album.folder {
                taken.insert(folder.to_lowercase(), album.artist.to_lowercase());
            }
        }
        Self { taken }
    }

    /// A folder for the album: its title, or "Title (Album artist)" when an
    /// album of another artist already uses the title.
    fn assign(&mut self, album: &Album) -> String {
        let artist = album.artist.to_lowercase();
        let base = album_folder(album.album_tag.as_deref());
        let with_artist = album_folder_with_artist(album.album_tag.as_deref(), &album.artist);
        let mut candidates = vec![base.clone(), with_artist.clone()];
        candidates.extend((2..100).map(|n| format!("{with_artist} {n}")));
        for name in candidates {
            match self.taken.get(&name.to_lowercase()) {
                Some(owner) if owner != &artist => continue,
                _ => {
                    self.taken.insert(name.to_lowercase(), artist);
                    return name;
                }
            }
        }
        base
    }
}

/// Builds the plan for syncing `albums` to the iPod at `root`.
pub fn plan_sync(
    root: &Path,
    albums: &[Album],
    ipod: &Library,
    free: u64,
    options: &SyncOptions,
) -> SyncPlan {
    let index = SongIndex::new(ipod);
    let mut folders = Folders::new(ipod);
    let mut planned_albums = Vec::new();
    let mut warnings = Vec::new();

    for album in albums {
        let folder = match &album.ipod_folder {
            Some(f) if !f.is_empty() => f.clone(),
            _ => folders.assign(album),
        };
        let dir = root.join("Music").join(&folder);
        let new_folder = !dir.exists();
        let mut planned = PlannedAlbum {
            album_id: album.id.clone(),
            title: album.title.clone(),
            artist: album.artist.clone(),
            folder: folder.clone(),
            new_folder,
            copies: Vec::new(),
            cover: None,
            skipped: Vec::new(),
            notes: Vec::new(),
        };
        let mut names: HashSet<String> = HashSet::new();
        for track in &album.tracks {
            if let Some(problem) = track_problems(track).into_iter().find(|p| p.skips()) {
                planned.skipped.push(Skipped {
                    source: track.path.clone(),
                    rel: None,
                    reason: problem.message(),
                });
                continue;
            }
            if let Some(at) = index.find(track) {
                let shown = if at.is_empty() { "/Music".into() } else { format!("/Music/{at}") };
                planned.skipped.push(Skipped {
                    source: track.path.clone(),
                    rel: None,
                    reason: format!("Already on the iPod in {shown}."),
                });
                continue;
            }
            let mut name = component(&track.file_name);
            // Two discs with "01 Intro.flac" each: put the disc in front.
            if names.contains(&name.to_lowercase()) {
                name = format!("{}-{name}", track.disc.unwrap_or(2));
            }
            let mut n = 2;
            let original = name.clone();
            while names.contains(&name.to_lowercase()) {
                name = match original.rsplit_once('.') {
                    Some((stem, ext)) => format!("{stem} ({n}).{ext}"),
                    None => format!("{original} ({n})"),
                };
                n += 1;
            }
            let (fit_folder, fit_name) = fit_path(&folder, &name);
            if fit_folder != folder {
                planned.notes.push("The folder name was shortened to keep paths under 255 bytes.".into());
            }
            names.insert(fit_name.to_lowercase());
            let rel = format!("/Music/{fit_folder}/{fit_name}");
            let dest = root.join("Music").join(&fit_folder).join(&fit_name);
            if dest.exists() {
                planned.skipped.push(Skipped {
                    source: track.path.clone(),
                    rel: Some(rel),
                    reason: "A file with this name is already on the iPod; it is left alone.".into(),
                });
                continue;
            }
            let edit = options.tag_edits.get(&track.path).filter(|e| !e.is_empty()).cloned();
            planned.copies.push(PlannedCopy {
                source: track.path.clone(),
                dest,
                rel,
                size: track.size,
                tag_changes: edit.as_ref().map(|e| e.describe()).unwrap_or_default(),
                edit,
            });
        }
        planned.notes.dedup();

        // Folder Sync reads embedded art only from FLAC, MP3, M4A and M4B: for other formats
        // the folder needs a cover file, whatever the cover option says.
        let required = crate::library::cover_file_required(album);
        if options.write_covers || required.is_some() {
            let existing = cover::ipod_cover_file(&dir);
            let chosen = options.covers.get(&album.id).cloned().or_else(|| default_cover(album));
            let cover_jpg = dir.join("cover.jpg");
            match (&existing, chosen) {
                (None, None) if required.is_some() => {
                    let message = format!(
                        "No cover found. Folder Sync needs a cover file for {}, so “{}” shows without a cover.",
                        required.as_deref().unwrap_or_default(),
                        album.title
                    );
                    planned.notes.push(message.clone());
                    warnings.push(message);
                }
                (_, None) => planned.notes.push("No cover found for this album.".into()),
                (Some(file), Some(_)) if !options.overwrite_covers => planned.notes.push(format!(
                    "Keeps the cover already on the iPod ({}).",
                    file_name(file)
                )),
                (Some(file), Some(_)) if !file_name(file).eq_ignore_ascii_case("cover.jpg") => {
                    planned.notes.push(format!(
                        "Keeps {} on the iPod; PodSync only replaces cover.jpg.",
                        file_name(file)
                    ))
                }
                (_, Some(source)) => {
                    if album.issue(&IssueKind::MixedCovers).is_some()
                        && !options.covers.contains_key(&album.id)
                    {
                        planned.notes.push(format!(
                            "The tracks have different covers; using the one {}. Choose another in the album details.",
                            source.describe()
                        ));
                    }
                    if !options.write_covers {
                        planned.notes.push(format!(
                            "Writes cover.jpg although covers are off: Folder Sync cannot read the art inside {}.",
                            required.as_deref().unwrap_or_default()
                        ));
                    }
                    planned.cover = Some(PlannedCover {
                        rel: format!("/Music/{folder}/cover.jpg"),
                        dest: cover_jpg,
                        description: format!("320x320 baseline JPEG from {}", source.describe()),
                        source,
                        replaces: existing.is_some(),
                    });
                }
            }
        }
        planned_albums.push(planned);
    }

    let copies = planned_albums.iter().flat_map(|a| a.copies.iter());
    let copy_count = copies.clone().count();
    let bytes: u64 = copies.clone().map(|c| c.size).sum();
    let cover_count = planned_albums.iter().filter(|a| a.cover.is_some()).count();
    let tag_change_count = copies.filter(|c| c.edit.is_some()).count();
    let skip_count = planned_albums.iter().map(|a| a.skipped.len()).sum();
    let needed = bytes + cover_count as u64 * COVER_ESTIMATE + SPACE_MARGIN;
    let enough_space = needed <= free || copy_count == 0;
    if !enough_space {
        warnings.push(format!(
            "Not enough free space: the sync needs {} and the iPod has {} free.",
            human_bytes(needed),
            human_bytes(free)
        ));
    }
    SyncPlan {
        ipod_root: root.to_path_buf(),
        albums: planned_albums,
        copy_count,
        bytes,
        free,
        enough_space,
        cover_count,
        tag_change_count,
        skip_count,
        warnings,
    }
}

pub fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1000.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}
