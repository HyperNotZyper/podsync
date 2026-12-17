//! "Fix all" for the Issues tab: one combined preview for every album on the iPod that has a
//! warning, then one album at a time.
//!
//! Only fixes that need no decision of yours are run: the ones [`plan_fixes`] would tick by
//! itself, plus one batch-wide choice for songs the iPod cannot play ("Make it playable" or
//! "Save battery"). "Remove from iPod" is never part of it. A problem that needs your input
//! (an unclear track order, different covers, a missing extension…) is listed apart.

use crate::fixplan::{apply_fixes, plan_fixes, Choice, FixPlan, Side};
use crate::library::{Album, Library, Severity};
use crate::progress::Tracker;
use crate::sync::{Phase, SyncProgress};
use crate::tags;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// What to do with songs the iPod cannot play, for the whole batch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Playable {
    /// "Make it playable" (the default).
    MakePlayable,
    /// "Save battery": 16-bit FLAC at 44.1 or 48 kHz.
    SaveBattery,
}

impl Playable {
    fn option(self) -> &'static str {
        match self {
            Playable::MakePlayable => "convert",
            Playable::SaveBattery => "convert-battery",
        }
    }
}

/// Whether a fix can be put back with Undo. Conversions cannot: the original stays in the music
/// folder instead.
pub fn has_undo(option: &str) -> bool {
    !matches!(option, "convert" | "convert-battery" | "remove")
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchItem {
    pub problem: String,
    pub option: String,
    /// What it does, in words ("Merge into one album").
    pub label: String,
    /// Exactly what changes, one line each.
    pub preview: Vec<String>,
    pub undo: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchAlbum {
    pub album_id: String,
    pub title: String,
    pub items: Vec<BatchItem>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NeedsInput {
    pub album_id: String,
    pub title: String,
    /// The folder under /Music, which tells albums with the same (or no) name apart.
    pub folder: Option<String>,
    /// What needs a decision or a hand.
    pub problems: Vec<NeedProblem>,
}

/// One problem PodSync leaves to you.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NeedProblem {
    /// Stable, so equal problems of several albums can be grouped ("other-NoAlbum").
    pub id: String,
    /// What is wrong, without a trailing full stop.
    pub title: String,
    /// What to do about it, when PodSync can say.
    pub note: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchPlan {
    pub albums: Vec<BatchAlbum>,
    pub needs_input: Vec<NeedsInput>,
    /// Some album has songs the iPod cannot play and a way to convert them: the batch asks once.
    pub asks_playable: bool,
    /// Fixes that Undo can put back, and fixes that it cannot.
    pub with_undo: usize,
    pub without_undo: usize,
    /// "3 albums, 5 fixes: 4 can be undone, 1 cannot (conversions keep the original in your music folder)".
    pub summary: String,
}

impl BatchPlan {
    /// The number on the button: albums that would be fixed.
    pub fn count(&self) -> usize {
        self.albums.len()
    }
}

fn has_warning(album: &Album) -> bool {
    album.issues.iter().any(|i| i.severity == Severity::Warning)
}

/// The cover.jpg the music folder has for the same album (same artist and title).
pub fn music_folder_cover(source: Option<&Library>, album: &Album) -> Option<PathBuf> {
    let same = |a: &str, b: &str| a.trim().to_lowercase() == b.trim().to_lowercase();
    source?
        .albums
        .iter()
        .find(|a| same(&a.title, &album.title) && same(&a.artist, &album.artist))
        .and_then(|a| a.cover_file.clone())
}

fn plan_of(ipod: &Library, source: Option<&Library>, album: &Album) -> FixPlan {
    let installed = ipod
        .root
        .join("Reprise/Extensions")
        .is_dir()
        .then(|| crate::checks::installed_extensions(&ipod.root));
    let cover = music_folder_cover(source, album);
    plan_fixes(
        album,
        Side::Ipod,
        Some(&ipod.root),
        installed.as_ref(),
        cover.as_deref(),
    )
}

/// The choices Fix all makes for one album, and what it leaves for you.
fn choices_for(plan: &FixPlan, playable: Playable) -> (Vec<Choice>, Vec<NeedProblem>) {
    let mut choices = Vec::new();
    let mut left = Vec::new();
    for p in &plan.problems {
        let pick = if p.id == "unplayable" {
            p.options
                .iter()
                .find(|o| o.id == playable.option())
                .map(|o| o.id.clone())
        } else {
            p.default_option
                .clone()
                .filter(|d| d != "remove" && p.options.iter().any(|o| &o.id == d))
        };
        match pick {
            Some(option) => choices.push(Choice {
                problem: p.id.clone(),
                option,
            }),
            None => left.push(NeedProblem {
                id: p.id.clone(),
                title: p.title.trim_end_matches('.').to_string(),
                note: p.note.clone(),
            }),
        }
    }
    (choices, left)
}

/// What Fix all would do. Reads only.
pub fn plan_fix_all(ipod: &Library, source: Option<&Library>, playable: Playable) -> BatchPlan {
    let mut out = BatchPlan::default();
    for album in ipod.albums.iter().filter(|a| has_warning(a)) {
        let plan = plan_of(ipod, source, album);
        if plan
            .problems
            .iter()
            .any(|p| p.id == "unplayable" && p.options.iter().any(|o| o.id == "convert"))
        {
            out.asks_playable = true;
        }
        let (choices, left) = choices_for(&plan, playable);
        if !choices.is_empty() {
            let items = choices
                .iter()
                .filter_map(|c| {
                    let option = plan
                        .problems
                        .iter()
                        .find(|p| p.id == c.problem)?
                        .options
                        .iter()
                        .find(|o| o.id == c.option)?;
                    Some(BatchItem {
                        problem: c.problem.clone(),
                        option: option.id.clone(),
                        label: option.label.clone(),
                        preview: option.preview.clone(),
                        undo: has_undo(&option.id),
                    })
                })
                .collect::<Vec<_>>();
            out.with_undo += items.iter().filter(|i| i.undo).count();
            out.without_undo += items.iter().filter(|i| !i.undo).count();
            out.albums.push(BatchAlbum {
                album_id: album.id.clone(),
                title: album.title.clone(),
                items,
            });
        }
        if !left.is_empty() {
            out.needs_input.push(NeedsInput {
                album_id: album.id.clone(),
                title: album.title.clone(),
                folder: album.folder.clone(),
                problems: left,
            });
        }
    }
    let fixes = out.with_undo + out.without_undo;
    out.summary = if out.albums.is_empty() {
        "Nothing can be fixed without your input.".into()
    } else {
        format!(
            "{} {}, {} {}: {} can be undone{}",
            out.albums.len(),
            if out.albums.len() == 1 {
                "album"
            } else {
                "albums"
            },
            fixes,
            if fixes == 1 { "fix" } else { "fixes" },
            out.with_undo,
            if out.without_undo > 0 {
                format!(
                    ", {} cannot (a conversion has no Undo; the original stays in your music folder)",
                    out.without_undo
                )
            } else {
                String::new()
            }
        )
    };
    out
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumResult {
    pub album_id: String,
    pub title: String,
    pub ok: bool,
    /// What was done, or what went wrong.
    pub summary: String,
    pub errors: Vec<String>,
    /// The Undo backup of this album, when it has one.
    pub backup: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchReport {
    /// "Fixing 3 albums" subject: the album when there is one, otherwise "N albums".
    pub subject: String,
    pub results: Vec<AlbumResult>,
    pub cancelled: bool,
    /// Albums that were not started because of Cancel.
    pub not_started: usize,
    /// Undo backups of the batch, oldest first, for "Undo all".
    pub backups: Vec<String>,
}

impl BatchReport {
    pub fn succeeded(&self) -> usize {
        self.results.iter().filter(|r| r.ok).count()
    }
    pub fn failed(&self) -> usize {
        self.results.iter().filter(|r| !r.ok).count()
    }
}

/// Fixes the albums one at a time. A failure does not stop the rest. `cancel` is looked at between
/// albums, so the album in hand is finished and what is done keeps its Undo.
#[allow(clippy::too_many_arguments)]
pub fn apply_fix_all(
    ipod: &Library,
    source: Option<&Library>,
    album_ids: &[String],
    playable: Playable,
    backups: &Path,
    cancel: &AtomicBool,
    log: &mut dyn FnMut(String),
    progress: &mut dyn FnMut(SyncProgress),
) -> BatchReport {
    let albums: Vec<&Album> = album_ids
        .iter()
        .filter_map(|id| ipod.albums.iter().find(|a| &a.id == id))
        .collect();
    let mut report = BatchReport {
        subject: match albums.as_slice() {
            [one] => one.title.clone(),
            many => format!("{} albums", many.len()),
        },
        ..Default::default()
    };
    let n = albums.len();
    const UNIT: u64 = 1000;
    let mut tracker = Tracker::new();
    for (i, album) in albums.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            report.cancelled = true;
            report.not_started = n - i;
            break;
        }
        let plan = plan_of(ipod, source, album);
        let (choices, _) = choices_for(&plan, playable);
        let mut result = AlbumResult {
            album_id: album.id.clone(),
            title: album.title.clone(),
            ..Default::default()
        };
        let start = i as u64 * UNIT;
        let total = n as u64 * UNIT;
        let eta = tracker.tick(start, total, i);
        progress(SyncProgress {
            phase: Phase::Tags,
            file: album.title.clone(),
            index: i,
            count: n,
            bytes_done: start,
            bytes_total: total,
            convert_index: 0,
            convert_count: 0,
            eta_secs: eta,
        });
        log(format!(
            "Fixing \"{}\" ({} of {}): {} chosen.",
            album.title,
            i + 1,
            n,
            choices.len()
        ));
        // Not the user's Cancel: that is honoured between albums, so this one is finished.
        let own = AtomicBool::new(false);
        let outcome = apply_fixes(
            &ipod.root,
            album,
            &plan,
            &choices,
            backups,
            &own,
            log,
            &mut |p| {
                let done = (p.bytes_done.min(p.bytes_total) * UNIT)
                    .checked_div(p.bytes_total)
                    .unwrap_or(0);
                let eta = tracker.tick(start + done, total, i);
                progress(SyncProgress {
                    bytes_done: start + done,
                    bytes_total: total,
                    index: i,
                    count: n,
                    eta_secs: eta,
                    file: if p.file.is_empty() {
                        album.title.clone()
                    } else {
                        p.file
                    },
                    ..p
                });
            },
        );
        match outcome {
            Ok(r) => {
                result.ok = r.errors.is_empty();
                result.errors = r.errors.clone();
                result.backup = r.backup.as_ref().map(|b| b.id.clone());
                result.summary = if r.done.is_empty() && r.errors.is_empty() {
                    "Nothing to do".into()
                } else {
                    r.done.join("; ")
                };
            }
            Err(e) => {
                result.ok = false;
                result.errors = vec![e.to_string()];
                result.summary = e.to_string();
            }
        }
        if let Some(id) = &result.backup {
            report.backups.push(id.clone());
        }
        log(if result.ok {
            format!("Fixed \"{}\": {}.", album.title, result.summary)
        } else {
            format!("Could not fix \"{}\": {}.", album.title, result.summary)
        });
        report.results.push(result);
    }
    report
}

/// "Undo all": puts back every backup of a batch, newest first. Returns what was undone and what
/// went wrong.
pub fn undo_all(backups: &Path, ids: &[String]) -> (Vec<tags::TagBackup>, Vec<String>) {
    let mut done = Vec::new();
    let mut errors = Vec::new();
    for id in ids.iter().rev() {
        match tags::undo(backups, id) {
            Ok(b) => done.push(b),
            Err(e) => errors.push(format!("{id}: {e}")),
        }
    }
    (done, errors)
}
