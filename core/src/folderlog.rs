//! Reads `Reprise/FolderSync.log` on the iPod (never writes it).
//!
//! Folder Sync overwrites this file on every run and writes no timestamps, and the iPod's clock
//! is unreliable, so nothing here compares times: the log only says what the last run did.
//! Parsing is tolerant: lines it does not know are kept as raw log.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// The file on the iPod, relative to its root.
pub const LOG_FILE: &str = "Reprise/FolderSync.log";

/// Said when the file is not there.
pub const NOT_FOUND: &str = "No Folder Sync log found (Folder Sync not installed or not run yet).";

/// Never read more than this much of the log.
const MAX_BYTES: u64 = 1 << 20;

/// A cover that Folder Sync did not accept in its last run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RejectedCover {
    /// The path from the log, such as "/Music/Manners/cover.jpg".
    pub path: String,
    /// What the log says, such as "artwork unsupported or invalid image".
    pub message: String,
    /// The album folder under /Music, such as "Manners".
    pub folder: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FolderSyncLog {
    /// Whether the log file exists.
    pub found: bool,
    /// `result=` of the last run: 0 is OK.
    pub result: Option<i64>,
    /// OK or failed, when the run wrote a result line.
    pub ok: Option<bool>,
    /// `to_parse=`: how many items Folder Sync read.
    pub to_parse: Option<u64>,
    /// The key=value pairs of the result line (wrote, verified, music, tracks, …).
    pub summary: BTreeMap<String, String>,
    pub rejected: Vec<RejectedCover>,
    /// Lines this reader does not know.
    pub unknown: Vec<String>,
    /// The whole log, line by line, for the "raw log" view.
    pub raw: Vec<String>,
}

impl FolderSyncLog {
    /// Whether the log names this album folder (case-insensitively, as FAT32 does) as rejected.
    pub fn rejects(&self, folder: &str) -> Option<&RejectedCover> {
        self.rejected.iter().find(|r| {
            r.folder
                .as_deref()
                .is_some_and(|f| f.eq_ignore_ascii_case(folder))
        })
    }
}

fn pairs(line: &str) -> Vec<(&str, &str)> {
    line.split_whitespace()
        .filter_map(|w| w.split_once('='))
        .collect()
}

/// The album folder of "/Music/<folder>/<file>".
fn folder_of(path: &str) -> Option<String> {
    let rest = path.strip_prefix("/Music/")?;
    let (folder, _file) = rest.rsplit_once('/')?;
    (!folder.is_empty()).then(|| folder.to_string())
}

/// Parses the text of a Folder Sync log.
pub fn parse(text: &str) -> FolderSyncLog {
    let mut log = FolderSyncLog {
        found: true,
        ..Default::default()
    };
    for line in text
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.trim().is_empty())
    {
        log.raw.push(line.to_string());
        if line.starts_with("Folder Sync ") || line.starts_with("arena_peak=") {
            continue; // the header and memory statistics: shown in the raw log only
        }
        if let Some((message, path)) = line.split_once(" | ") {
            if message.to_lowercase().contains("artwork") && path.trim_start().starts_with('/') {
                let path = path.trim().to_string();
                log.rejected.push(RejectedCover {
                    folder: folder_of(&path),
                    message: message.trim().to_string(),
                    path,
                });
                continue;
            }
        }
        if line.starts_with("to_parse=") {
            if let Some((_, n)) = pairs(line).into_iter().find(|(k, _)| *k == "to_parse") {
                log.to_parse = n.parse().ok();
            }
            continue;
        }
        if line.starts_with("result=") {
            for (k, v) in pairs(line) {
                log.summary.insert(k.to_string(), v.to_string());
            }
            log.result = log.summary.get("result").and_then(|v| v.parse().ok());
            log.ok = log.result.map(|r| r == 0);
            continue;
        }
        log.unknown.push(line.to_string());
    }
    log
}

/// Reads the log on the iPod. A missing or unreadable file gives `found: false`.
pub fn read(root: &Path) -> FolderSyncLog {
    use std::io::Read;
    let Ok(file) = std::fs::File::open(root.join(LOG_FILE)) else {
        return FolderSyncLog::default();
    };
    let mut bytes = Vec::new();
    if file.take(MAX_BYTES).read_to_end(&mut bytes).is_err() {
        return FolderSyncLog::default();
    }
    parse(&String::from_utf8_lossy(&bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE: &str = "Folder Sync filesystem=FAT32 free_heap=44448976 arena=30408704\n\
to_parse=3 staging=memory\n\
artwork unsupported or invalid image | /Music/Manners/cover.jpg\n\
arena_peak=1141152 failed_request=0 input_db=245248 staged_bytes=0\n\
result=0 wrote=1 verified=1 music=142 videos=0 tracks=142 playlists=0 kept=142 added=0 updated=0 moved=0 removed=0 skipped=0\n";

    #[test]
    fn reads_the_example_log() {
        let log = parse(EXAMPLE);
        assert!(log.found);
        assert_eq!(
            (log.result, log.ok, log.to_parse),
            (Some(0), Some(true), Some(3))
        );
        assert_eq!(log.rejected.len(), 1);
        assert_eq!(log.rejected[0].path, "/Music/Manners/cover.jpg");
        assert_eq!(log.rejected[0].folder.as_deref(), Some("Manners"));
        assert_eq!(
            log.rejected[0].message,
            "artwork unsupported or invalid image"
        );
        assert_eq!(log.summary["wrote"], "1");
        assert_eq!(log.summary["tracks"], "142");
        assert_eq!(log.raw.len(), 5);
        assert!(log.unknown.is_empty(), "{:?}", log.unknown);
        assert!(
            log.rejects("manners").is_some(),
            "FAT32 compares without case"
        );
        assert!(log.rejects("Other").is_none());
    }

    #[test]
    fn a_log_without_errors_has_no_rejected_covers() {
        let log = parse("Folder Sync filesystem=FAT32 free_heap=1 arena=2\nto_parse=0 staging=memory\nresult=0 wrote=0 verified=0 music=5 tracks=5\n");
        assert!(log.rejected.is_empty());
        assert_eq!((log.ok, log.to_parse), (Some(true), Some(0)));
    }

    #[test]
    fn a_failed_run_and_unknown_lines_are_kept() {
        let log = parse("to_parse=9 staging=memory\nsomething new happened\nresult=-5 wrote=0\nartwork too large | /Music/Folder With Spaces_ Name/front.png\n");
        assert_eq!((log.result, log.ok), (Some(-5), Some(false)));
        assert_eq!(log.unknown, vec!["something new happened"]);
        assert_eq!(
            log.rejected[0].folder.as_deref(),
            Some("Folder With Spaces_ Name")
        );
        assert_eq!(log.rejected[0].message, "artwork too large");
    }

    #[test]
    fn missing_and_empty_logs() {
        let dir = tempfile::tempdir().unwrap();
        let missing = read(dir.path());
        assert!(!missing.found && missing.rejected.is_empty() && missing.ok.is_none());
        std::fs::create_dir_all(dir.path().join("Reprise")).unwrap();
        std::fs::write(dir.path().join(LOG_FILE), "").unwrap();
        let empty = read(dir.path());
        assert!(
            empty.found && empty.raw.is_empty() && empty.ok.is_none() && empty.result.is_none()
        );
    }

    #[test]
    fn reading_leaves_the_file_alone() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("Reprise")).unwrap();
        let file = dir.path().join(LOG_FILE);
        std::fs::write(&file, EXAMPLE).unwrap();
        let before = std::fs::metadata(&file).unwrap().modified().unwrap();
        let _ = read(dir.path());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), EXAMPLE);
        assert_eq!(
            std::fs::metadata(&file).unwrap().modified().unwrap(),
            before
        );
    }
}
