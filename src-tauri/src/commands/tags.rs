//! Tag edits with backup and undo.

use crate::state::{blocking, lock, log, AppState};
use podsync_core::library::match_tracks;
use podsync_core::sync::SyncProgress;
use podsync_core::tags::{self, TagBackup, TagEdit, TagOutcome};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager};

/// Writes one edit to every file, after saving their tags to a backup. Files on the iPod are
/// written in place where possible. Progress goes to `on_progress`; `cancel_sync` stops it after
/// the current file, which is then put back.
#[tauri::command]
pub async fn edit_tags(
    app: AppHandle,
    paths: Vec<PathBuf>,
    edit: TagEdit,
    description: String,
    on_progress: Channel<SyncProgress>,
) -> Result<TagOutcome, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let _writing = state
            .writing
            .try_lock()
            .map_err(|_| "Another task is still running.")?;
        let root = lock(&state.ipod)?.as_ref().map(|l| l.root.clone());
        let edits: Vec<_> = paths.iter().map(|p| (p.clone(), edit.clone())).collect();
        let outcome = run_tags(&app, &edits, &description, root.as_deref(), &on_progress)?;
        log(
            &app,
            format!(
                "{description}: changed {} of {} files ({}).{}",
                outcome.done,
                outcome.total,
                edit.describe().join(", "),
                backup_note(&outcome)
            ),
        );
        Ok(outcome)
    })
    .await
}

pub fn backup_note(outcome: &TagOutcome) -> String {
    let mut note = outcome
        .backup
        .as_ref()
        .map(|b| format!(" Backup {}.", b.id))
        .unwrap_or_default();
    if outcome.cancelled {
        note.push_str(" Stopped by you.");
    }
    note
}

/// Runs tag edits with the shared cancel flag, forgetting the cached tags of what was touched.
pub fn run_tags(
    app: &AppHandle,
    edits: &[(PathBuf, TagEdit)],
    description: &str,
    ipod_root: Option<&std::path::Path>,
    on_progress: &Channel<SyncProgress>,
) -> Result<TagOutcome, String> {
    let state = app.state::<AppState>();
    state.cancel.store(false, Ordering::Relaxed);
    let on_ipod = |p: &std::path::Path| ipod_root.is_some_and(|r| p.starts_with(r));
    let outcome = tags::apply_with_backup_run(
        edits,
        &state.paths.tag_backups_dir(),
        description,
        &on_ipod,
        &state.cancel,
        &mut |line| log(app, line),
        &mut |p| {
            let _ = on_progress.send(p);
        },
    );
    // Whatever happened, what is cached about these files may be out of date.
    let mut cache = lock(&state.cache)?;
    for (p, _) in edits {
        cache.forget(p);
    }
    outcome
}

#[tauri::command]
pub fn list_tag_backups(app: AppHandle) -> Vec<TagBackup> {
    tags::list_backups(&app.state::<AppState>().paths.tag_backups_dir())
}

/// Puts one change back and tidies what PodSync remembers about it.
fn undo_one(app: &AppHandle, id: &str) -> Result<TagBackup, String> {
    let state = app.state::<AppState>();
    let backup = tags::undo(&state.paths.tag_backups_dir(), id)?;
    let mut cache = lock(&state.cache)?;
    for e in &backup.entries {
        cache.forget(&e.path);
    }
    if !backup.files.is_empty() {
        let file = state.paths.cover_state_file();
        let mut covers = podsync_core::coverstate::CoverState::load(&file);
        for f in &backup.files {
            if let Some(folder) = f.path.parent().and_then(|d| d.file_name()) {
                covers.undone(&folder.to_string_lossy());
            }
        }
        let _ = covers.save(&file);
    }
    log(
        app,
        format!(
            "Undid \"{}\" for {} files.",
            backup.description,
            backup.entries.len() + backup.files.len()
        ),
    );
    Ok(backup)
}

#[tauri::command]
pub async fn undo_tags(app: AppHandle, id: String) -> Result<TagBackup, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let _writing = state
            .writing
            .try_lock()
            .map_err(|_| "Another task is still running.")?;
        undo_one(&app, &id)
    })
    .await
}

/// "Undo all" of a Fix all batch: every backup, newest first. One that cannot be undone is
/// reported and the rest still are.
#[tauri::command]
pub async fn undo_many(app: AppHandle, ids: Vec<String>) -> Result<UndoMany, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let _writing = state
            .writing
            .try_lock()
            .map_err(|_| "Another task is still running.")?;
        let mut out = UndoMany::default();
        for id in ids.iter().rev() {
            match undo_one(&app, id) {
                Ok(_) => out.undone += 1,
                Err(e) => out.errors.push(format!("{id}: {e}")),
            }
        }
        Ok(out)
    })
    .await
}

#[derive(Debug, Default, serde::Serialize)]
pub struct UndoMany {
    pub undone: usize,
    pub errors: Vec<String>,
}

/// For files on one side, the same songs on the other side ("ipod" or "source").
#[tauri::command]
pub fn match_tracks_on(
    app: AppHandle,
    paths: Vec<PathBuf>,
    other: String,
) -> Result<Vec<Option<PathBuf>>, String> {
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
