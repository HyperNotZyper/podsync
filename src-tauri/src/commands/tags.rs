//! Tag edits with backup and undo.

use crate::state::{blocking, lock, log, AppState};
use podsync_core::library::match_tracks;
use podsync_core::tags::{self, TagBackup, TagEdit};
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

/// Writes one edit to every file, after saving their tags to a backup.
#[tauri::command]
pub async fn edit_tags(app: AppHandle, paths: Vec<PathBuf>, edit: TagEdit, description: String) -> Result<TagBackup, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let _writing = state.writing.try_lock().map_err(|_| "Another task is still running.")?;
        let edits: Vec<_> = paths.iter().map(|p| (p.clone(), edit.clone())).collect();
        let backup = tags::apply_with_backup(&edits, &state.paths.tag_backups_dir(), &description)?;
        let mut cache = lock(&state.cache)?;
        for p in &paths {
            cache.forget(p);
        }
        log(&app, format!("{description}: changed {} files ({}). Backup {}.", paths.len(), edit.describe().join(", "), backup.id));
        Ok(backup)
    })
    .await
}

#[tauri::command]
pub fn list_tag_backups(app: AppHandle) -> Vec<TagBackup> {
    tags::list_backups(&app.state::<AppState>().paths.tag_backups_dir())
}

#[tauri::command]
pub async fn undo_tags(app: AppHandle, id: String) -> Result<TagBackup, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let _writing = state.writing.try_lock().map_err(|_| "Another task is still running.")?;
        let backup = tags::undo(&state.paths.tag_backups_dir(), &id)?;
        let mut cache = lock(&state.cache)?;
        for e in &backup.entries {
            cache.forget(&e.path);
        }
        log(&app, format!("Undid \"{}\" for {} files.", backup.description, backup.entries.len()));
        Ok(backup)
    })
    .await
}

/// For files on one side, the same songs on the other side ("ipod" or "source").
#[tauri::command]
pub fn match_tracks_on(app: AppHandle, paths: Vec<PathBuf>, other: String) -> Result<Vec<Option<PathBuf>>, String> {
    let state = app.state::<AppState>();
    let source = lock(&state.source)?;
    let ipod = lock(&state.ipod)?;
    let (from, to) = match other.as_str() {
        "ipod" => (source.as_ref(), ipod.as_ref()),
        _ => (ipod.as_ref(), source.as_ref()),
    };
    let (Some(from), Some(to)) = (from, to) else {
        return Ok(vec![None; paths.len()]);
    };
    let tracks: Vec<_> = paths.iter().filter_map(|p| from.track(p)).collect();
    if tracks.len() != paths.len() {
        return Err("Some songs are no longer in the scanned library; press Refresh.".into());
    }
    Ok(match_tracks(&tracks, to))
}
