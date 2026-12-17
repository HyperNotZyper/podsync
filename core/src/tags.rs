//! Tag edits with a backup of the original values before every change.
//!
//! Backups live as JSON in ~/.local/share/podsync/tag-backups/ and can be
//! undone, which writes the original values back.

use crate::Result;
use lofty::config::WriteOptions;
use lofty::prelude::*;
use lofty::tag::Tag;
use serde::{Deserialize, Serialize};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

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

impl TagSnapshot {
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
    /// The file is a copy on the iPod: writing it may use the padding of the FLAC file.
    #[serde(default)]
    pub ipod: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TagBackup {
    pub id: String,
    pub created: String,
    pub description: String,
    pub entries: Vec<BackupEntry>,
    /// Files other than tags that the change replaced or created (covers), so Undo can put the
    /// old ones back.
    #[serde(default)]
    pub files: Vec<FileBackup>,
    #[serde(default)]
    pub undone: bool,
}

/// A file a change replaced (its old content is kept in the backup store) or created.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FileBackup {
    pub path: PathBuf,
    /// The old content, as a file name inside `<id>.files/`; `None` when the file was new, which
    /// Undo removes.
    pub saved: Option<String>,
}

fn files_dir(backups: &Path, id: &str) -> PathBuf {
    backups.join(format!("{id}.files"))
}

/// Starts a backup for a change to files other than tags. Nothing is written until `finish_files_backup`.
pub fn begin_files_backup(description: &str) -> TagBackup {
    TagBackup {
        id: new_id(),
        created: crate::log::stamp(SystemTime::now()).1,
        description: description.to_string(),
        entries: Vec::new(),
        files: Vec::new(),
        undone: false,
    }
}

/// Copies `path` into the backup store, if it exists, before it is replaced.
pub fn keep_file(backups: &Path, backup: &mut TagBackup, path: &Path) -> Result<()> {
    if !path.exists() {
        backup.files.push(FileBackup {
            path: path.to_path_buf(),
            saved: None,
        });
        return Ok(());
    }
    let dir = files_dir(backups, &backup.id);
    std::fs::create_dir_all(&dir).map_err(|e| crate::io_err(dir.display(), e))?;
    let name = format!("{}", backup.files.len());
    std::fs::copy(path, dir.join(&name)).map_err(|e| crate::io_err(path.display(), e))?;
    backup.files.push(FileBackup {
        path: path.to_path_buf(),
        saved: Some(name),
    });
    Ok(())
}

/// Writes the backup file; call once the first replaced file is kept.
pub fn save_files_backup(backups: &Path, backup: &TagBackup) -> Result<()> {
    crate::settings::write_json_atomic(&backup_file(backups, &backup.id), backup)
}

/// Forgets a backup (and its saved files) after nothing was changed.
pub fn drop_backup(backups: &Path, id: &str) {
    let _ = std::fs::remove_file(backup_file(backups, id));
    let _ = std::fs::remove_dir_all(files_dir(backups, id));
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

/// How a file was written, for the Sync Log and the tests.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WriteStats {
    /// The tags went into space the file already had (FLAC padding); the audio was not touched.
    pub in_place: bool,
    /// Bytes written to the file.
    pub bytes: u64,
    pub took: Duration,
}

/// Writes an edit to one file without a backup. Use [`apply_with_backup`].
/// This is the plain lofty write, used for files in the music folder.
pub fn write_edit(path: &Path, edit: &TagEdit) -> Result<()> {
    write_plain(path, edit).map(|_| ())
}

fn write_plain(path: &Path, edit: &TagEdit) -> Result<WriteStats> {
    let started = Instant::now();
    let mut file = open(path)?;
    apply_to_tag(main_tag(&mut file), edit);
    file.save_to_path(path, WriteOptions::default())
        .map_err(|e| format!("Could not write tags to {}: {e}", path.display()))?;
    let bytes = std::fs::metadata(crate::paths::long(path))
        .map(|m| m.len())
        .unwrap_or(0);
    Ok(WriteStats {
        in_place: false,
        bytes,
        took: started.elapsed(),
    })
}

/// Padding PodSync leaves in a FLAC file on the iPod when it has to make room, so the next tag
/// change fits without moving the audio.
const IPOD_PADDING: usize = 16 * 1024;

const BLOCK_PADDING: u8 = 1;

struct Block {
    ty: u8,
    data: Vec<u8>,
}

/// The start of a plain FLAC file: the blocks before the audio. `None` for anything else (an ID3v2
/// tag in front, another format, a damaged file), which then gets the ordinary write.
fn flac_head(path: &Path) -> Result<Option<(Vec<Block>, u64)>> {
    let fail = |e: std::io::Error| crate::io_err(path.display(), e);
    let mut file = std::fs::File::open(crate::paths::long(path)).map_err(fail)?;
    let mut marker = [0u8; 4];
    if file.read_exact(&mut marker).is_err() || &marker != b"fLaC" {
        return Ok(None);
    }
    let mut blocks = Vec::new();
    let mut len = 4u64;
    loop {
        let mut header = [0u8; 4];
        if file.read_exact(&mut header).is_err() {
            return Ok(None);
        }
        let size = u32::from_be_bytes([0, header[1], header[2], header[3]]) as usize;
        let mut data = vec![0u8; size];
        if file.read_exact(&mut data).is_err() {
            return Ok(None);
        }
        len += 4 + size as u64;
        blocks.push(Block {
            ty: header[0] & 0x7f,
            data,
        });
        if header[0] & 0x80 != 0 {
            return Ok(Some((blocks, len)));
        }
    }
}

fn blocks_from(bytes: &[u8]) -> Option<Vec<Block>> {
    let mut at = 4;
    let mut blocks = Vec::new();
    loop {
        let header = bytes.get(at..at + 4)?;
        let size = u32::from_be_bytes([0, header[1], header[2], header[3]]) as usize;
        let data = bytes.get(at + 4..at + 4 + size)?.to_vec();
        blocks.push(Block {
            ty: header[0] & 0x7f,
            data,
        });
        at += 4 + size;
        if header[0] & 0x80 != 0 {
            return (at == bytes.len()).then_some(blocks);
        }
    }
}

fn blocks_to_bytes(blocks: &[Block]) -> Vec<u8> {
    let mut out = b"fLaC".to_vec();
    for (i, b) in blocks.iter().enumerate() {
        let last = if i + 1 == blocks.len() { 0x80 } else { 0 };
        let size = b.data.len() as u32;
        out.push(last | b.ty);
        out.extend_from_slice(&size.to_be_bytes()[1..]);
        out.extend_from_slice(&b.data);
    }
    out
}

fn blocks_len(blocks: &[Block]) -> usize {
    4 + blocks.iter().map(|b| 4 + b.data.len()).sum::<usize>()
}

/// Gives the blocks exactly `target` bytes by resizing the padding, if that is possible.
fn fit_to(blocks: &mut Vec<Block>, target: usize) -> bool {
    let have = blocks_len(blocks) as isize;
    let delta = target as isize - have;
    if let Some(pad) = blocks.iter_mut().rev().find(|b| b.ty == BLOCK_PADDING) {
        let size = pad.data.len() as isize + delta;
        if size < 0 {
            return false;
        }
        pad.data.resize(size as usize, 0);
        return true;
    }
    if delta == 0 {
        return true;
    }
    if delta >= 4 {
        blocks.push(Block {
            ty: BLOCK_PADDING,
            data: vec![0; delta as usize - 4],
        });
        return true;
    }
    false
}

/// Sets the padding of the blocks to `size` bytes, adding a block when there is none.
fn set_padding(blocks: &mut Vec<Block>, size: usize) {
    match blocks.iter_mut().rev().find(|b| b.ty == BLOCK_PADDING) {
        Some(pad) => pad.data.resize(size, 0),
        None => blocks.push(Block {
            ty: BLOCK_PADDING,
            data: vec![0; size],
        }),
    }
}

/// Replaces the first `old_len` bytes of a file by `head`, moving the rest if the lengths differ.
fn replace_head(path: &Path, old_len: u64, head: &[u8]) -> std::io::Result<()> {
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(crate::paths::long(path))?;
    let file_len = file.metadata()?.len();
    let new_len = head.len() as u64;
    let mut buf = vec![0u8; 1024 * 1024];
    if new_len > old_len {
        let diff = new_len - old_len;
        file.set_len(file_len + diff)?;
        let mut cursor = file_len;
        while cursor > old_len {
            let n = ((cursor - old_len).min(buf.len() as u64)) as usize;
            let from = cursor - n as u64;
            file.seek(SeekFrom::Start(from))?;
            file.read_exact(&mut buf[..n])?;
            file.seek(SeekFrom::Start(from + diff))?;
            file.write_all(&buf[..n])?;
            cursor = from;
        }
    } else if new_len < old_len {
        let diff = old_len - new_len;
        let mut cursor = old_len;
        while cursor < file_len {
            let n = ((file_len - cursor).min(buf.len() as u64)) as usize;
            file.seek(SeekFrom::Start(cursor))?;
            file.read_exact(&mut buf[..n])?;
            file.seek(SeekFrom::Start(cursor - diff))?;
            file.write_all(&buf[..n])?;
            cursor += n as u64;
        }
        file.set_len(file_len - diff)?;
    }
    file.seek(SeekFrom::Start(0))?;
    file.write_all(head)?;
    file.sync_data()
}

/// Writes an edit to a FLAC file on the iPod. The new tag goes into the padding the file already
/// has, so only the first few KB are written; the audio (tens or hundreds of MB over USB) is not
/// moved. When the tag does not fit, the file is rewritten once with 16 KB of padding so the next
/// change fits. `None` when the file is not a plain FLAC file.
fn write_flac_in_place(path: &Path, edit: &TagEdit) -> Result<Option<WriteStats>> {
    let started = Instant::now();
    let Some((old_blocks, old_len)) = flac_head(path)? else {
        return Ok(None);
    };
    let old_bytes = blocks_to_bytes(&old_blocks);
    // lofty edits just these bytes, which hold everything it reads and rewrites.
    let mut cursor = std::io::Cursor::new(old_bytes.clone());
    let parsed = match lofty::probe::Probe::new(&mut cursor).guess_file_type() {
        Ok(probe) => probe.read().ok(),
        Err(_) => None,
    };
    let Some(mut tagged) = parsed else {
        return Ok(None);
    };
    apply_to_tag(main_tag(&mut tagged), edit);
    if tagged
        .save_to(&mut cursor, WriteOptions::new().preferred_padding(0))
        .is_err()
    {
        return Ok(None);
    }
    let Some(mut blocks) = blocks_from(&cursor.into_inner()) else {
        return Ok(None);
    };
    let in_place = fit_to(&mut blocks, old_len as usize);
    if !in_place {
        set_padding(&mut blocks, IPOD_PADDING);
    }
    let head = blocks_to_bytes(&blocks);
    if head == old_bytes {
        return Ok(Some(WriteStats {
            in_place: true,
            bytes: 0,
            took: started.elapsed(),
        }));
    }
    let bytes = if in_place {
        head.len() as u64
    } else {
        std::fs::metadata(crate::paths::long(path))
            .map(|m| m.len())
            .unwrap_or(0)
            + head.len() as u64
            - old_len
    };
    replace_head(path, old_len, &head)
        .map_err(|e| format!("Could not write tags to {}: {e}", path.display()))?;
    Ok(Some(WriteStats {
        in_place,
        bytes,
        took: started.elapsed(),
    }))
}

/// Writes one edit to a file and reads it back to be sure. On the iPod a FLAC file is changed in
/// place when possible. `ipod` must be false for the files in the music folder, which always get
/// the ordinary lofty write.
pub fn write_checked(path: &Path, edit: &TagEdit, ipod: bool) -> Result<WriteStats> {
    let stats = match if ipod {
        write_flac_in_place(path, edit)?
    } else {
        None
    } {
        Some(stats) => stats,
        None => write_plain(path, edit)?,
    };
    let now = snapshot(path)?;
    if let Some(field) = mismatch(&now, edit) {
        return Err(format!(
            "{}: {field} was not saved; the file still shows the old value.",
            path.display()
        ));
    }
    Ok(stats)
}

/// The first field of an edit that a read-back does not show.
fn mismatch(now: &TagSnapshot, edit: &TagEdit) -> Option<&'static str> {
    let check =
        |name: &'static str, want: &Option<String>, got: &Option<String>| match want.as_deref() {
            None => None,
            Some("") => got.is_some().then_some(name),
            Some(v) => (got.as_deref().map(str::trim) != Some(v.trim())).then_some(name),
        };
    check("TITLE", &edit.title, &now.title)
        .or_else(|| check("ARTIST", &edit.artist, &now.artist))
        .or_else(|| check("ALBUM", &edit.album, &now.album))
        .or_else(|| check("ALBUMARTIST", &edit.album_artist, &now.album_artist))
        .or_else(|| check("GENRE", &edit.genre, &now.genre))
        .or_else(|| check("TRACKNUMBER", &edit.track, &now.track))
        .or_else(|| check("DISCNUMBER", &edit.disc, &now.disc))
        .or_else(|| match edit.compilation {
            Some(false) => now
                .compilation
                .as_deref()
                .is_some_and(|c| c != "0")
                .then_some("COMPILATION"),
            Some(true) => now.compilation.is_none().then_some("COMPILATION"),
            None => None,
        })
}

fn restore(path: &Path, before: &TagSnapshot, fast: bool) -> Result<()> {
    let edit = TagEdit {
        title: Some(before.title.clone().unwrap_or_default()),
        artist: Some(before.artist.clone().unwrap_or_default()),
        album: Some(before.album.clone().unwrap_or_default()),
        album_artist: Some(before.album_artist.clone().unwrap_or_default()),
        genre: Some(before.genre.clone().unwrap_or_default()),
        year: Some(before.year.clone().unwrap_or_default()),
        track: Some(before.track.clone().unwrap_or_default()),
        disc: Some(before.disc.clone().unwrap_or_default()),
        compilation: Some(before.compilation.is_some()),
    };
    match if fast {
        write_flac_in_place(path, &edit)?
    } else {
        None
    } {
        Some(_) => Ok(()),
        None => write_plain(path, &edit)
            .map(|_| ())
            .map_err(|e| e.replace("write tags to", "restore tags of")),
    }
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

/// What a run of tag writes did.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TagOutcome {
    /// The backup of the files that were changed; `None` when none was.
    pub backup: Option<TagBackup>,
    pub done: usize,
    pub total: usize,
    pub cancelled: bool,
    pub in_place: usize,
    pub rewritten: usize,
}

fn short_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    match path.parent().and_then(|p| p.file_name()) {
        Some(dir) => format!("{}/{name}", dir.to_string_lossy()),
        None => name.to_string(),
    }
}

/// Saves the current tags of every file to a backup, then applies the edits one file at a time,
/// reporting progress and a line for each file. `ipod` says the files are copies on the iPod.
///
/// Setting `cancel` stops after the current file: that file is put back from the backup, the
/// files already done stay changed (and the backup lists just those, so Undo works), and the rest
/// is not touched. If a write fails, everything done so far is put back and the error returned.
pub fn apply_with_backup_run(
    edits: &[(PathBuf, TagEdit)],
    backups: &Path,
    description: &str,
    ipod: &dyn Fn(&Path) -> bool,
    cancel: &AtomicBool,
    log: &mut dyn FnMut(String),
    progress: &mut dyn FnMut(crate::sync::SyncProgress),
) -> Result<TagOutcome> {
    let edits: Vec<_> = edits.iter().filter(|(_, e)| !e.is_empty()).collect();
    if edits.is_empty() {
        return Err("Nothing to change.".into());
    }
    let mut entries = Vec::new();
    let mut sizes = Vec::new();
    for (path, edit) in &edits {
        entries.push(BackupEntry {
            path: path.clone(),
            before: snapshot(path)?,
            changes: edit.describe(),
            ipod: ipod(path),
        });
        sizes.push(
            std::fs::metadata(crate::paths::long(path))
                .map(|m| m.len())
                .unwrap_or(0),
        );
    }
    let mut backup = TagBackup {
        id: new_id(),
        created: crate::log::stamp(SystemTime::now()).1,
        description: description.to_string(),
        entries,
        files: Vec::new(),
        undone: false,
    };
    // The backup is on disk before any file changes.
    crate::settings::write_json_atomic(&backup_file(backups, &backup.id), &backup)?;
    let total = edits.len();
    let bytes_total: u64 = sizes.iter().sum();
    let mut tracker = crate::progress::Tracker::new();
    let mut outcome = TagOutcome {
        total,
        ..Default::default()
    };
    let mut bytes_done = 0u64;
    let mut emit = |index: usize, file: &str, bytes_done: u64, eta: Option<u64>| {
        progress(crate::sync::SyncProgress {
            phase: crate::sync::Phase::Tags,
            file: file.to_string(),
            index,
            count: total,
            bytes_done,
            bytes_total,
            convert_index: 0,
            convert_count: 0,
            eta_secs: eta,
        })
    };
    for (i, (path, edit)) in edits.iter().enumerate() {
        let name = short_name(path);
        if cancel.load(Ordering::Relaxed) {
            outcome.cancelled = true;
            break;
        }
        emit(
            i,
            &name,
            bytes_done,
            tracker.tick(bytes_done, bytes_total, i),
        );
        match write_checked(path, edit, ipod(path)) {
            Ok(stats) => {
                if cancel.load(Ordering::Relaxed) {
                    // Asked to stop while this file was being written: put it back as it was.
                    let _ = restore(path, &backup.entries[i].before, ipod(path));
                    log(format!("Tags of {name}: stopped; put back as it was."));
                    outcome.cancelled = true;
                    break;
                }
                outcome.done += 1;
                if stats.in_place {
                    outcome.in_place += 1;
                } else {
                    outcome.rewritten += 1;
                }
                log(format!(
                    "Tags of {name}: {}; {} in {:.2} s.",
                    edit.describe().join(", "),
                    if stats.in_place {
                        format!(
                            "in place ({} written)",
                            crate::plan::human_bytes(stats.bytes)
                        )
                    } else {
                        format!(
                            "rewrote the whole file ({})",
                            crate::plan::human_bytes(stats.bytes)
                        )
                    },
                    stats.took.as_secs_f64()
                ));
                bytes_done += sizes[i];
            }
            Err(error) => {
                for entry in &backup.entries[..i] {
                    let _ = restore(&entry.path, &entry.before, entry.ipod);
                }
                let _ = restore(path, &backup.entries[i].before, ipod(path));
                let _ = std::fs::remove_file(backup_file(backups, &backup.id));
                log(format!(
                    "Tags of {name}: failed ({error}). Changes so far were undone."
                ));
                return Err(format!("{error} Changes so far were undone."));
            }
        }
    }
    emit(outcome.done, "", bytes_done, Some(0));
    if outcome.done < total {
        // Only the files that were changed belong to the backup.
        backup.entries.truncate(outcome.done);
        if outcome.done == 0 {
            let _ = std::fs::remove_file(backup_file(backups, &backup.id));
        } else {
            crate::settings::write_json_atomic(&backup_file(backups, &backup.id), &backup)?;
        }
    }
    outcome.backup = (outcome.done > 0).then_some(backup);
    Ok(outcome)
}

/// [`apply_with_backup_run`] without progress, for the copies a sync makes and for the tests.
pub fn apply_with_backup(
    edits: &[(PathBuf, TagEdit)],
    backups: &Path,
    description: &str,
) -> Result<TagBackup> {
    apply_to_backup(edits, backups, description, true)
}

/// Like [`apply_with_backup`] for files in the music folder (`ipod` false).
pub fn apply_to_backup(
    edits: &[(PathBuf, TagEdit)],
    backups: &Path,
    description: &str,
    ipod: bool,
) -> Result<TagBackup> {
    let cancel = AtomicBool::new(false);
    apply_with_backup_run(
        edits,
        backups,
        description,
        &|_| ipod,
        &cancel,
        &mut |_| {},
        &mut |_| {},
    )?
    .backup
    .ok_or_else(|| "Nothing to change.".into())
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
        if let Err(e) = restore(&entry.path, &entry.before, entry.ipod) {
            failed.push(e);
        }
    }
    for file in &backup.files {
        let result = match &file.saved {
            Some(name) => {
                let saved = files_dir(backups, &backup.id).join(name);
                let part = file.path.with_extension("podsync-undo");
                std::fs::copy(&saved, &part)
                    .and_then(|_| std::fs::rename(&part, &file.path))
                    .map_err(|e| crate::io_err(file.path.display(), e))
            }
            None => match std::fs::remove_file(&file.path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    Err(crate::io_err(file.path.display(), e))
                }
                _ => Ok(()),
            },
        };
        if let Err(e) = result {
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
