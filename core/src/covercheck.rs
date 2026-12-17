//! Cover Check: one row per album folder on the iPod saying whether its cover meets the known
//! requirements and whether the iPod rejected it in its last Folder Sync run. Reads only.
//!
//! "OK" means the file meets the requirements and the log does not list it as rejected. PodSync
//! cannot see what the iPod screen shows.

use crate::cover::{self, Profile};
use crate::coverstate::CoverState;
use crate::folderlog::FolderSyncLog;
use crate::library::Library;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CoverStatus {
    Ok,
    /// Fixed by PodSync and not checked against the log yet.
    Waiting,
    /// PodSync changed it and the log of the last run does not list it as rejected.
    NotRejected,
    NeedsFix,
    Rejected,
    MarkedWrong,
    NoCover,
    Unreadable,
}

impl CoverStatus {
    pub fn label(self) -> &'static str {
        match self {
            CoverStatus::Ok => "OK",
            CoverStatus::Waiting => "Fixed, waiting for the iPod to import it",
            CoverStatus::NotRejected => "Not rejected in the last Folder Sync run",
            CoverStatus::NeedsFix => "Needs fix",
            CoverStatus::Rejected => "Rejected by iPod",
            CoverStatus::MarkedWrong => "Marked as wrong",
            CoverStatus::NoCover => "No cover file",
            CoverStatus::Unreadable => "Unreadable",
        }
    }
}

/// What the file looks like inside.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileFacts {
    /// "JPEG" or "PNG"
    pub format: String,
    pub width: u32,
    pub height: u32,
    /// "baseline" or "progressive" (JPEG only)
    pub coding: String,
    /// "2x2,1x1,1x1" (JPEG only)
    pub sampling: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverRow {
    pub album_id: String,
    pub album: String,
    pub folder: String,
    /// "/Music/Manners/cover.jpg"; none without a cover file.
    pub rel: Option<String>,
    pub file: Option<PathBuf>,
    pub status: CoverStatus,
    pub reasons: Vec<String>,
    pub facts: Option<FileFacts>,
    /// The line of the Folder Sync log that names this cover.
    pub rejected: Option<String>,
    /// Without a cover file Folder Sync may fall back on art inside FLAC, MP3, M4A and M4B files.
    pub embedded_art: bool,
    pub profile_written: Option<Profile>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverScan {
    pub rows: Vec<CoverRow>,
    pub cancelled: bool,
    /// "62 covers: 58 OK, 3 need fixing, 1 rejected by the iPod"
    pub summary: String,
}

fn facts_of(path: &Path, data: &[u8]) -> Option<FileFacts> {
    let bytes = data.len() as u64;
    let _ = path;
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        let w = u32::from_be_bytes(data.get(16..20)?.try_into().ok()?);
        let h = u32::from_be_bytes(data.get(20..24)?.try_into().ok()?);
        return Some(FileFacts {
            format: "PNG".into(),
            width: w,
            height: h,
            coding: String::new(),
            sampling: String::new(),
            bytes,
        });
    }
    let f = cover::inspect_jpeg(data)?;
    Some(FileFacts {
        format: "JPEG".into(),
        width: f.width,
        height: f.height,
        coding: if f.progressive {
            "progressive"
        } else if f.baseline {
            "baseline"
        } else {
            "other"
        }
        .into(),
        sampling: f.sampling_text(),
        bytes,
    })
}

/// Reads every album's cover and sets its status. `progress(done, total)` is called as it goes;
/// `cancel` stops after the album in hand, and the rows so far are returned.
pub fn scan_covers(
    ipod: &Library,
    state: &CoverState,
    log: &FolderSyncLog,
    key: &dyn Fn(&str) -> String,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(usize, usize),
) -> CoverScan {
    let mut scan = CoverScan::default();
    let total = ipod.albums.len();
    for (i, album) in ipod.albums.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            scan.cancelled = true;
            break;
        }
        progress(i, total);
        let folder = album.folder.clone().unwrap_or_default();
        let entry = state.entry(&key(&folder));
        let rejected = log
            .rejects(&folder)
            .map(|r| format!("{} | {}", r.message, r.path));
        let mut row = CoverRow {
            album_id: album.id.clone(),
            album: album.title.clone(),
            rel: album
                .cover_file
                .as_ref()
                .and_then(|f| f.file_name())
                .map(|n| format!("/Music/{folder}/{}", n.to_string_lossy())),
            file: album.cover_file.clone(),
            folder,
            status: CoverStatus::Ok,
            reasons: Vec::new(),
            facts: None,
            rejected: rejected.clone(),
            embedded_art: album
                .tracks
                .iter()
                .any(|t| !t.pictures.is_empty() && crate::playback::embedded_cover_read(&t.path)),
            profile_written: entry.profile,
        };
        match &album.cover_file {
            None => row.status = CoverStatus::NoCover,
            Some(file) => match std::fs::read(file) {
                Err(_) => {
                    row.status = CoverStatus::Unreadable;
                    row.reasons.push("the file cannot be read".into());
                }
                Ok(data) => {
                    row.facts = facts_of(file, &data);
                    let reasons = cover::cover_reasons(&data);
                    let unreadable = reasons.iter().any(|r| r.code == "unreadable");
                    row.reasons = reasons.into_iter().map(|r| r.text).collect();
                    row.status = if unreadable {
                        CoverStatus::Unreadable
                    } else if entry.waiting {
                        CoverStatus::Waiting
                    } else if rejected.is_some() {
                        CoverStatus::Rejected
                    } else if !row.reasons.is_empty() {
                        CoverStatus::NeedsFix
                    } else if entry.marked_wrong {
                        CoverStatus::MarkedWrong
                    } else if entry.changed && log.found {
                        CoverStatus::NotRejected
                    } else {
                        CoverStatus::Ok
                    };
                }
            },
        }
        scan.rows.push(row);
    }
    scan.summary = summary(&scan.rows);
    scan
}

/// "62 covers: 58 OK, 3 need fixing, 1 rejected by the iPod".
pub fn summary(rows: &[CoverRow]) -> String {
    let n = |s: CoverStatus| rows.iter().filter(|r| r.status == s).count();
    let ok = n(CoverStatus::Ok) + n(CoverStatus::NotRejected);
    let mut parts = Vec::new();
    let mut add = |count: usize, text: String| {
        if count > 0 {
            parts.push(text);
        }
    };
    add(ok, format!("{ok} OK"));
    add(
        n(CoverStatus::Waiting),
        format!("{} waiting for the iPod", n(CoverStatus::Waiting)),
    );
    add(
        n(CoverStatus::NeedsFix),
        format!(
            "{} need{} fixing",
            n(CoverStatus::NeedsFix),
            if n(CoverStatus::NeedsFix) == 1 {
                "s"
            } else {
                ""
            }
        ),
    );
    add(
        n(CoverStatus::Rejected),
        format!("{} rejected by the iPod", n(CoverStatus::Rejected)),
    );
    add(
        n(CoverStatus::MarkedWrong),
        format!("{} marked as wrong", n(CoverStatus::MarkedWrong)),
    );
    add(
        n(CoverStatus::NoCover),
        format!("{} without a cover file", n(CoverStatus::NoCover)),
    );
    add(
        n(CoverStatus::Unreadable),
        format!("{} unreadable", n(CoverStatus::Unreadable)),
    );
    let total = rows.len();
    format!(
        "{total} cover{}{}{}",
        if total == 1 { "" } else { "s" },
        if parts.is_empty() { "" } else { ": " },
        parts.join(", ")
    )
}

/// Plain text for a report to RepriseOS: per album the status, the reasons, the JPEG facts and
/// the log line. Only paths relative to the iPod; nothing personal.
pub fn report(scan: &CoverScan, log: &FolderSyncLog) -> String {
    let mut out = String::new();
    out.push_str("PodSync Cover Check report\n");
    out.push_str(
        "Paths are relative to the iPod. PodSync cannot see what the iPod screen shows.\n\n",
    );
    out.push_str(&format!("{}\n", scan.summary));
    if log.found {
        out.push_str(&format!(
            "Folder Sync log: result={} to_parse={} (no timestamps; from the last run)\n",
            log.result
                .map(|r| r.to_string())
                .unwrap_or_else(|| "?".into()),
            log.to_parse
                .map(|r| r.to_string())
                .unwrap_or_else(|| "?".into())
        ));
    } else {
        out.push_str(&format!("{}\n", crate::folderlog::NOT_FOUND));
    }
    for row in &scan.rows {
        out.push_str(&format!("\n[{}] {}\n", row.folder, row.status.label()));
        match (&row.rel, &row.facts) {
            (Some(rel), Some(f)) => {
                let mut line = format!("  file: {rel} ({} {}\u{d7}{}", f.format, f.width, f.height);
                if !f.coding.is_empty() {
                    line.push_str(&format!(", {}, sampling {}", f.coding, f.sampling));
                }
                line.push_str(&format!(", {} bytes)\n", f.bytes));
                out.push_str(&line);
            }
            (Some(rel), None) => {
                out.push_str(&format!("  file: {rel} (not readable as a JPEG or PNG)\n"))
            }
            (None, _) => out.push_str("  file: none\n"),
        }
        if !row.reasons.is_empty() {
            out.push_str(&format!("  reasons: {}\n", row.reasons.join(", ")));
        }
        if let Some(p) = row.profile_written {
            out.push_str(&format!("  last written by PodSync as {}\n", p.label()));
        }
        if let Some(line) = &row.rejected {
            out.push_str(&format!("  log: {line}\n"));
        }
    }
    if !log.unknown.is_empty() {
        out.push_str("\nOther log lines:\n");
        for l in &log.unknown {
            out.push_str(&format!("  {l}\n"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(status: CoverStatus) -> CoverRow {
        CoverRow {
            album_id: String::new(),
            album: "A".into(),
            folder: "A".into(),
            rel: None,
            file: None,
            status,
            reasons: vec![],
            facts: None,
            rejected: None,
            embedded_art: false,
            profile_written: None,
        }
    }

    #[test]
    fn the_summary_counts_like_the_spec_example() {
        let mut rows: Vec<CoverRow> = (0..58).map(|_| row(CoverStatus::Ok)).collect();
        rows.extend((0..3).map(|_| row(CoverStatus::NeedsFix)));
        rows.push(row(CoverStatus::Rejected));
        assert_eq!(
            summary(&rows),
            "62 covers: 58 OK, 3 need fixing, 1 rejected by the iPod"
        );
        assert_eq!(
            summary(&[row(CoverStatus::NeedsFix)]),
            "1 cover: 1 needs fixing"
        );
        assert_eq!(summary(&[]), "0 covers");
    }
}
