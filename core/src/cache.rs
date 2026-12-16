//! Scan cache: tags of files that have not changed (same size and time) are
//! not read again, so a second scan is quick.

use crate::media::{read_track, TrackInfo};
use crate::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Version 2 added what each format extension needs; version 3 the bitrate.
const VERSION: u32 = 3;

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct ScanCache {
    version: u32,
    entries: HashMap<PathBuf, TrackInfo>,
    #[serde(skip)]
    dirty: bool,
    #[serde(skip)]
    pub hits: usize,
}

impl ScanCache {
    pub fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice::<ScanCache>(&b).ok())
            .filter(|c| c.version == VERSION)
            .unwrap_or(ScanCache {
                version: VERSION,
                ..Default::default()
            })
    }

    pub fn save(&mut self, path: &Path) -> Result<()> {
        if !self.dirty {
            return Ok(());
        }
        self.version = VERSION;
        crate::settings::write_json_atomic(path, self)?;
        self.dirty = false;
        Ok(())
    }

    /// Track info from the cache when the file is unchanged, else read fresh.
    pub fn track(&mut self, path: &Path) -> Result<TrackInfo> {
        let meta = std::fs::metadata(path).map_err(|e| crate::io_err(path.display(), e))?;
        let modified = crate::media::modified_secs(&meta);
        if let Some(hit) = self.entries.get(path) {
            if hit.size == meta.len() && hit.modified == modified {
                self.hits += 1;
                return Ok(hit.clone());
            }
        }
        let info = read_track(path)?;
        self.entries.insert(path.to_path_buf(), info.clone());
        self.dirty = true;
        Ok(info)
    }

    /// Drops entries below a folder that no longer exist.
    pub fn prune(&mut self, root: &Path) {
        let before = self.entries.len();
        self.entries
            .retain(|path, _| !path.starts_with(root) || path.exists());
        self.dirty |= before != self.entries.len();
    }

    pub fn forget(&mut self, path: &Path) {
        self.dirty |= self.entries.remove(path).is_some();
    }
}
