//! Settings remembered between runs, in ~/.config/podsync/settings.json.

use crate::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// The music folders, all scanned together.
    pub source_dirs: Vec<PathBuf>,
    /// The single music folder of earlier versions; moved into `source_dirs` when loaded.
    #[serde(skip_serializing)]
    pub source_dir: Option<PathBuf>,
    /// The first-start choice of music folders was made (or skipped).
    pub sources_chosen: bool,
    /// An iPod folder chosen by hand, reopened at the next start.
    pub last_ipod: Option<PathBuf>,
    /// The iPod used last, by its stable id (FireWire GUID or volume id), not by mount path.
    pub last_ipod_id: Option<String>,
    /// Mount an iPod that is plugged in but not mounted (Linux, through udisks2). On by default.
    pub auto_mount: bool,
    /// Sync new albums as soon as an iPod is plugged in (off by default).
    pub auto_sync: bool,
    /// After such an automatic sync, eject the iPod safely (off by default).
    pub auto_eject: bool,
    /// Replace an existing cover.jpg on the iPod when syncing.
    pub overwrite_covers: bool,
    /// Write a cover.jpg for every album that has art.
    pub write_covers: bool,
    /// What to do with songs the iPod cannot play, once the user chose "Remember my choice";
    /// None asks every time.
    pub convert_choice: Option<crate::plan::Unplayable>,
    /// Save battery: also convert everything above 16-bit or 48 kHz, which the iPod would
    /// otherwise convert while playing.
    pub save_battery: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            source_dirs: Vec::new(),
            source_dir: None,
            sources_chosen: false,
            last_ipod: None,
            last_ipod_id: None,
            auto_mount: true,
            auto_sync: false,
            auto_eject: false,
            overwrite_covers: false,
            write_covers: true,
            convert_choice: None,
            save_battery: false,
        }
    }
}

impl Settings {
    /// Missing or unreadable settings fall back to the defaults.
    pub fn load(path: &Path) -> Self {
        let mut settings: Settings = std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        if let Some(old) = settings.source_dir.take() {
            if !settings.source_dirs.contains(&old) {
                settings.source_dirs.push(old);
            }
            settings.sources_chosen = true;
        }
        settings
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        write_json_atomic(path, self)
    }
}

/// Writes JSON next to the target and renames it into place.
pub(crate) fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| crate::io_err(dir.display(), e))?;
    }
    let tmp = path.with_extension("json.tmp");
    let bytes = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, bytes).map_err(|e| crate::io_err(tmp.display(), e))?;
    std::fs::rename(&tmp, path).map_err(|e| crate::io_err(path.display(), e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("config/settings.json");
        assert_eq!(Settings::load(&file), Settings::default());
        let settings = Settings {
            source_dirs: vec!["/music".into(), "/more".into()],
            sources_chosen: true,
            last_ipod_id: Some("fw:000A".into()),
            auto_sync: true,
            overwrite_covers: true,
            ..Default::default()
        };
        settings.save(&file).unwrap();
        assert_eq!(Settings::load(&file), settings);
    }

    #[test]
    fn the_old_single_music_folder_moves_into_the_list() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        std::fs::write(
            &file,
            r#"{"sourceDir": "/music", "lastIpod": "/ipod", "writeCovers": false}"#,
        )
        .unwrap();
        let loaded = Settings::load(&file);
        assert_eq!(loaded.source_dirs, vec![std::path::PathBuf::from("/music")]);
        assert!(loaded.sources_chosen);
        assert!(loaded.source_dir.is_none());
        assert!(!loaded.auto_sync && !loaded.auto_eject);
        assert!(!loaded.write_covers);
    }
}
