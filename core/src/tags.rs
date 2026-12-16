//! Tag edits with a backup of the original values before every change.
//!
//! Backups live as JSON in ~/.local/share/podsync/tag-backups/ and can be
//! undone, which writes the original values back.

use crate::Result;
use lofty::config::WriteOptions;
use lofty::prelude::*;
use lofty::tag::Tag;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The tags PodSync can change. In an edit, `None` leaves a field alone and
/// an empty string removes it.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct TagEdit {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    pub year: Option<String>,
    pub track: Option<String>,
    pub disc: Option<String>,
    /// `Some(false)` removes the COMPILATION flag.
    pub compilation: Option<bool>,
}

impl TagEdit {
    pub fn is_empty(&self) -> bool {
        self == &TagEdit::default()
    }

    /// The fields this edit changes, as "ALBUM → High Times".
    pub fn describe(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut text = |name: &str, v: &Option<String>| {
            if let Some(v) = v {
                out.push(if v.is_empty() {
                    format!("{name} removed")
                } else {
                    format!("{name} → {v}")
                });
            }
        };
        text("TITLE", &self.title);
        text("ARTIST", &self.artist);
        text("ALBUM", &self.album);
        text("ALBUMARTIST", &self.album_artist);
        text("GENRE", &self.genre);
        text("YEAR", &self.year);
        text("TRACKNUMBER", &self.track);
        text("DISCNUMBER", &self.disc);
        match self.compilation {
            Some(true) => out.push("COMPILATION → 1".into()),
            Some(false) => out.push("COMPILATION removed".into()),
            None => {}
        }
        out
    }
}

/// The values of every field PodSync edits, as they were before a change.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TagSnapshot {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    pub genre: Option<String>,
    pub year: Option<String>,
    pub track: Option<String>,
    pub disc: Option<String>,
    pub compilation: Option<String>,
}

const KEYS: [ItemKey; 9] = [
    ItemKey::TrackTitle,
    ItemKey::TrackArtist,
    ItemKey::AlbumTitle,
    ItemKey::AlbumArtist,
    ItemKey::Genre,
    ItemKey::Year,
    ItemKey::TrackNumber,
    ItemKey::DiscNumber,
    ItemKey::FlagCompilation,
];

impl TagSnapshot {
    fn fields(&self) -> [&Option<String>; 9] {
        [
            &self.title,
            &self.artist,
            &self.album,
            &self.album_artist,
            &self.genre,
            &self.year,
            &self.track,
            &self.disc,
            &self.compilation,
        ]
    }

    fn read(tag: &Tag) -> Self {
        let get = |k: ItemKey| tag.get_string(k).map(str::to_string);
        Self {
            title: get(ItemKey::TrackTitle),
            artist: get(ItemKey::TrackArtist),
            album: get(ItemKey::AlbumTitle),
            album_artist: get(ItemKey::AlbumArtist),
            genre: get(ItemKey::Genre),
            year: get(ItemKey::Year),
            track: get(ItemKey::TrackNumber),
            disc: get(ItemKey::DiscNumber),
            compilation: get(ItemKey::FlagCompilation),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BackupEntry {
    pub path: PathBuf,
    pub before: TagSnapshot,
    pub changes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TagBackup {
    pub id: String,
    pub created: String,
    pub description: String,
    pub entries: Vec<BackupEntry>,
    #[serde(default)]
    pub undone: bool,
}

fn open(path: &Path) -> Result<lofty::file::TaggedFile> {
    crate::media::open(path)
}

/// The tag PodSync edits: the file's main tag, created when missing.
fn main_tag(file: &mut lofty::file::TaggedFile) -> &mut Tag {
    let kind = file.primary_tag_type();
    if file.tag(kind).is_none() {
        file.insert_tag(Tag::new(kind));
    }
    file.tag_mut(kind).expect("tag inserted above")
}

fn set(tag: &mut Tag, key: ItemKey, value: &Option<String>) {
    match value.as_deref() {
        None => {}
        Some("") => tag.remove_key(key),
        Some(v) => {
            tag.insert_text(key, v.to_string());
        }
    }
}

fn apply_to_tag(tag: &mut Tag, edit: &TagEdit) {
    set(tag, ItemKey::TrackTitle, &edit.title);
    set(tag, ItemKey::TrackArtist, &edit.artist);
    set(tag, ItemKey::AlbumTitle, &edit.album);
    set(tag, ItemKey::AlbumArtist, &edit.album_artist);
    set(tag, ItemKey::Genre, &edit.genre);
    set(tag, ItemKey::Year, &edit.year);
    set(tag, ItemKey::TrackNumber, &edit.track);
    set(tag, ItemKey::DiscNumber, &edit.disc);
    match edit.compilation {
        Some(true) => {
            tag.insert_text(ItemKey::FlagCompilation, "1".into());
        }
        Some(false) => tag.remove_key(ItemKey::FlagCompilation),
        None => {}
    }
}

/// Reads the values an edit would change, for the backup.
pub fn snapshot(path: &Path) -> Result<TagSnapshot> {
    let mut file = open(path)?;
    Ok(TagSnapshot::read(main_tag(&mut file)))
}

/// Writes an edit to one file without a backup. Use [`apply_with_backup`].
pub fn write_edit(path: &Path, edit: &TagEdit) -> Result<()> {
    let mut file = open(path)?;
    apply_to_tag(main_tag(&mut file), edit);
    file.save_to_path(path, WriteOptions::default())
        .map_err(|e| format!("Could not write tags to {}: {e}", path.display()))
}

fn restore(path: &Path, before: &TagSnapshot) -> Result<()> {
    let mut file = open(path)?;
    let tag = main_tag(&mut file);
    for (key, value) in KEYS.iter().zip(before.fields()) {
        match value {
            Some(v) => {
                tag.insert_text(*key, v.clone());
            }
            None => tag.remove_key(*key),
        }
    }
    file.save_to_path(path, WriteOptions::default())
        .map_err(|e| format!("Could not restore tags of {}: {e}", path.display()))
}

fn backup_file(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.json"))
}

fn new_id() -> String {
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    format!("{}-{:09}", now.as_secs(), now.subsec_nanos())
}

/// Saves the current tags of every file to a backup, then applies the edits.
/// If an edit fails, the files already changed are put back.
pub fn apply_with_backup(
    edits: &[(PathBuf, TagEdit)],
    backups: &Path,
    description: &str,
) -> Result<TagBackup> {
    let edits: Vec<_> = edits.iter().filter(|(_, e)| !e.is_empty()).collect();
    if edits.is_empty() {
        return Err("Nothing to change.".into());
    }
    let mut entries = Vec::new();
    for (path, edit) in &edits {
        entries.push(BackupEntry {
            path: path.clone(),
            before: snapshot(path)?,
            changes: edit.describe(),
        });
    }
    let backup = TagBackup {
        id: new_id(),
        created: crate::log::stamp(SystemTime::now()).1,
        description: description.to_string(),
        entries,
        undone: false,
    };
    // The backup is on disk before any file changes.
    crate::settings::write_json_atomic(&backup_file(backups, &backup.id), &backup)?;
    for (i, (path, edit)) in edits.iter().enumerate() {
        if let Err(error) = write_edit(path, edit) {
            for entry in &backup.entries[..i] {
                let _ = restore(&entry.path, &entry.before);
            }
            return Err(format!("{error}. Changes so far were undone."));
        }
    }
    Ok(backup)
}

pub fn list_backups(backups: &Path) -> Vec<TagBackup> {
    let mut list: Vec<TagBackup> = std::fs::read_dir(backups)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| serde_json::from_slice(&std::fs::read(e.path()).ok()?).ok())
        .collect();
    list.sort_by(|a, b| b.id.cmp(&a.id));
    list
}

/// Writes the original values of a backup back to its files.
pub fn undo(backups: &Path, id: &str) -> Result<TagBackup> {
    let file = backup_file(backups, id);
    let mut backup: TagBackup = serde_json::from_slice(
        &std::fs::read(&file).map_err(|e| crate::io_err(file.display(), e))?,
    )
    .map_err(|e| format!("Backup {id} is damaged: {e}"))?;
    if backup.undone {
        return Err("This change was already undone.".into());
    }
    let mut failed = Vec::new();
    for entry in &backup.entries {
        if let Err(e) = restore(&entry.path, &entry.before) {
            failed.push(e);
        }
    }
    if !failed.is_empty() {
        return Err(failed.join("\n"));
    }
    backup.undone = true;
    crate::settings::write_json_atomic(&file, &backup)?;
    Ok(backup)
}

/// The edits that merge tracks into one album: same ALBUM and ALBUMARTIST,
/// no COMPILATION flag.
pub fn merge_edits(paths: &[PathBuf], album: &str, album_artist: &str) -> Vec<(PathBuf, TagEdit)> {
    paths
        .iter()
        .map(|p| {
            (
                p.clone(),
                TagEdit {
                    album: Some(album.to_string()),
                    album_artist: Some(album_artist.to_string()),
                    compilation: Some(false),
                    ..Default::default()
                },
            )
        })
        .collect()
}
