//! "Fix covers" and "Rewrite cover": a new, iPod-safe cover.jpg for albums on the iPod.
//!
//! The picture comes from the original music folder on the PC (cover.jpg, folder.jpg, … or
//! embedded art); when there is none, from the cover.jpg already on the iPod. Originals are never
//! changed. The previous cover.jpg goes into the Undo store. Planning writes nothing.

use crate::cover::{self, CoverReason, Profile};
use crate::library::{Album, Library};
use crate::plan::{default_cover, CoverSource};
use crate::tags::{self, TagBackup};
use crate::Result;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverRequest {
    pub album_id: String,
    pub profile: Profile,
    /// Write the same iPod-safe file again with a new modification time.
    #[serde(default)]
    pub rewrite: bool,
    /// Write even when the file meets the known requirements (a cover the iPod rejected, or one
    /// the user marked as wrong).
    #[serde(default)]
    pub force: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverItem {
    pub album_id: String,
    pub album: String,
    pub folder: String,
    /// "/Music/Manners/cover.jpg"
    pub rel: String,
    pub dest: PathBuf,
    /// An existing file this replaces, as its name; it goes into the Undo store first.
    pub replaces: Option<String>,
    /// Why the cover needs a fix, in plain words.
    pub reasons: Vec<String>,
    /// Where the picture comes from, in words.
    pub source: String,
    #[serde(skip)]
    pub source_kind: Option<CoverSource>,
    /// What is done to the picture ("cropped around the centre to 500×500, scaled to 320×320").
    pub change: String,
    pub profile: Profile,
    pub rewrite: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverPlan {
    pub items: Vec<CoverItem>,
    /// Albums that get nothing, with the reason.
    pub skipped: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverReport {
    pub done: usize,
    pub total: usize,
    pub cancelled: bool,
    pub errors: Vec<String>,
    pub backup: Option<TagBackup>,
    /// The album folders that were written, with the profile used.
    pub written: Vec<(String, Profile)>,
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn same_album(a: &Album, b: &Album) -> bool {
    let n = |s: &str| s.trim().to_lowercase();
    n(&a.title) == n(&b.title) && n(&a.artist) == n(&b.artist)
}

/// What would be done for these requests. Reads only.
pub fn plan_cover_fixes(
    ipod: &Library,
    source: Option<&Library>,
    requests: &[CoverRequest],
) -> CoverPlan {
    let mut plan = CoverPlan::default();
    for request in requests {
        let Some(album) = ipod.albums.iter().find(|a| a.id == request.album_id) else {
            plan.skipped
                .push("An album is no longer on the iPod.".into());
            continue;
        };
        let (Some(dir), Some(folder)) = (album.dirs.first(), album.folder.clone()) else {
            plan.skipped
                .push(format!("{}: the album has no folder.", album.title));
            continue;
        };
        let existing = album.cover_file.clone();
        let existing_bytes = existing.as_ref().and_then(|f| std::fs::read(f).ok());
        let reasons: Vec<CoverReason> = match (&existing, &existing_bytes) {
            (Some(_), Some(bytes)) => cover::cover_reasons(bytes),
            (Some(_), None) => vec![CoverReason {
                code: "unreadable".into(),
                text: "the file cannot be read".into(),
            }],
            (None, _) => vec![CoverReason {
                code: "missing".into(),
                text: "no cover file in the folder".into(),
            }],
        };
        if request.rewrite {
            if !(existing.is_some() && existing_bytes.is_some() && reasons.is_empty()) {
                plan.skipped.push(format!("{}: only a cover that meets the requirements can be rewritten; use Fix instead.", album.title));
                continue;
            }
        } else if reasons.is_empty() && !request.force {
            plan.skipped.push(format!(
                "{}: the cover already meets the known requirements.",
                album.title
            ));
            continue;
        }

        // The picture: the music folder first, then what is on the iPod.
        let from_music = source
            .and_then(|s| s.albums.iter().find(|a| same_album(a, album)))
            .and_then(default_cover);
        let (kind, source_text) = if request.rewrite {
            let file = existing.clone().expect("checked above");
            (
                CoverSource::File { path: file.clone() },
                format!("the same file ({})", name_of(&file)),
            )
        } else if let Some(k) = from_music {
            let text = match &k {
                CoverSource::File { path } => format!("{} in your music folder", name_of(path)),
                CoverSource::Track { path } => {
                    format!("art embedded in {} in your music folder", name_of(path))
                }
            };
            (k, text)
        } else if let Some(file) = existing.clone().filter(|_| existing_bytes.is_some()) {
            (
                CoverSource::File { path: file.clone() },
                format!("{} on the iPod", name_of(&file)),
            )
        } else if let Some(k) = default_cover(album) {
            let text = format!("{} on the iPod", k.describe());
            (k, text)
        } else {
            plan.skipped.push(format!(
                "{}: no picture found in the music folder or on the iPod.",
                album.title
            ));
            continue;
        };

        // In place when the existing cover is a JPEG: it keeps its name (and its place in
        // Folder Sync's order). Anything else is replaced by cover.jpg.
        let existing_is_jpeg = existing.as_ref().is_some_and(|f| {
            matches!(
                f.extension()
                    .map(|e| e.to_string_lossy().to_lowercase())
                    .as_deref(),
                Some("jpg" | "jpeg")
            )
        });
        let dest = match (&existing, existing_is_jpeg) {
            (Some(f), true) => f.clone(),
            _ => dir.join("cover.jpg"),
        };
        let change = if request.rewrite {
            "written again with a new modification time".to_string()
        } else {
            let from = source_dimensions(&kind);
            match from {
                Some(size) => format!(
                    "JPEG from {}\u{d7}{}: {}",
                    size.0,
                    size.1,
                    cover::describe_change(size)
                ),
                None => "320\u{d7}320 JPEG".into(),
            }
        };
        plan.items.push(CoverItem {
            album_id: album.id.clone(),
            album: album.title.clone(),
            rel: format!("/Music/{folder}/{}", name_of(&dest)),
            folder,
            dest,
            replaces: existing.as_ref().map(|f| name_of(f)),
            reasons: reasons.into_iter().map(|r| r.text).collect(),
            source: source_text,
            source_kind: Some(kind),
            change,
            profile: request.profile,
            rewrite: request.rewrite,
        });
    }
    plan
}

fn source_dimensions(kind: &CoverSource) -> Option<(u32, u32)> {
    let data = kind.load().ok()?;
    image::load_from_memory(&data)
        .ok()
        .map(|i| image::GenericImageView::dimensions(&i))
}

fn sha(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

/// A short name for what the backup is about: the album for one, "N albums" for several.
pub fn subject(items: &[CoverItem]) -> String {
    match items {
        [] => String::new(),
        [one] => one.album.clone(),
        many => format!("{} albums", many.len()),
    }
}

/// Writes one cover: the old file is kept first, the new one is written beside it and swapped in,
/// then read back and checked (same SHA-256, meets the requirements).
fn write_one(item: &CoverItem, backups: &Path, backup: &mut TagBackup) -> Result<Vec<u8>> {
    let kind = item
        .source_kind
        .as_ref()
        .ok_or("No picture to make the cover from.")?;
    let data = kind.load()?;
    let bytes = if item.rewrite {
        data
    } else {
        cover::make_cover(&data, item.profile)?.0
    };
    let reasons = cover::cover_reasons(&bytes);
    if !reasons.is_empty() {
        return Err(format!(
            "{}: the new cover does not meet the requirements ({}); nothing was changed.",
            item.rel,
            reasons
                .iter()
                .map(|r| r.text.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let old_name = item.dest.parent().and_then(|d| {
        // An old cover with another name (a PNG) is replaced by cover.jpg and kept in Undo.
        item.replaces
            .as_ref()
            .map(|n| d.join(n))
            .filter(|p| p != &item.dest)
    });
    tags::keep_file(backups, backup, &item.dest)?;
    if let Some(old) = &old_name {
        tags::keep_file(backups, backup, old)?;
    }
    tags::save_files_backup(backups, backup)?;
    let part = item.dest.with_extension("jpg.podsync-part");
    std::fs::write(&part, &bytes).map_err(|e| crate::io_err(part.display(), e))?;
    if let Ok(file) = std::fs::File::open(&part) {
        let _ = file.sync_all();
    }
    std::fs::rename(&part, &item.dest).map_err(|e| {
        let _ = std::fs::remove_file(&part);
        crate::io_err(item.dest.display(), e)
    })?;
    if let Some(old) = &old_name {
        let _ = std::fs::remove_file(old);
    }
    // Read it back: what is on the iPod must be what was made.
    let back = std::fs::read(&item.dest).map_err(|e| crate::io_err(item.dest.display(), e))?;
    if sha(&back) != sha(&bytes) || !cover::cover_reasons(&back).is_empty() {
        return Err(format!(
            "{}: what was written does not match what was made.",
            item.rel
        ));
    }
    Ok(bytes)
}

/// Writes the planned covers. With `into`, the old covers are kept in that backup (a Fix that also
/// changed tags has one Undo). `progress(done, total, rel)` is called before each; `cancel` stops
/// before the next one (finished covers stay and can be undone).
pub fn apply_cover_fixes(
    plan: &CoverPlan,
    backups: &Path,
    into: Option<TagBackup>,
    cancel: &AtomicBool,
    log: &mut dyn FnMut(String),
    progress: &mut dyn FnMut(usize, usize, &str),
) -> CoverReport {
    let mut report = CoverReport {
        total: plan.items.len(),
        ..Default::default()
    };
    if plan.items.is_empty() {
        report.backup = into;
        return report;
    }
    let first = &plan.items[0];
    let n = plan.items.len();
    let description = match (first.rewrite, n) {
        (true, 1) => format!("Rewrite cover of \u{201c}{}\u{201d}", subject(&plan.items)),
        (true, _) => format!("Rewrite covers of {}", subject(&plan.items)),
        (false, 1) => format!("Fix cover of \u{201c}{}\u{201d}", subject(&plan.items)),
        (false, _) => format!("Fix covers of {}", subject(&plan.items)),
    };
    let had_backup = into.is_some();
    let mut backup = into.unwrap_or_else(|| tags::begin_files_backup(&description));
    for (i, item) in plan.items.iter().enumerate() {
        progress(i, plan.items.len(), &item.rel);
        if cancel.load(Ordering::Relaxed) {
            report.cancelled = true;
            break;
        }
        match write_one(item, backups, &mut backup) {
            Ok(bytes) => {
                report.done += 1;
                report.written.push((item.folder.clone(), item.profile));
                log(format!(
                    "{} {}: {} bytes, {}, from {}; the old file is in Undo.",
                    if item.rewrite { "Rewrote" } else { "Wrote" },
                    item.rel,
                    bytes.len(),
                    if item.rewrite {
                        "same content".to_string()
                    } else {
                        item.profile.label().to_string()
                    },
                    item.source
                ));
            }
            Err(e) => {
                log(format!("Cover not written: {e}"));
                report.errors.push(e);
            }
        }
    }
    if report.done == 0 && !had_backup {
        tags::drop_backup(backups, &backup.id);
    } else {
        // Only what was written stays in the backup.
        let _ = tags::save_files_backup(backups, &backup);
        report.backup = Some(backup);
    }
    report
}
