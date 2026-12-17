//! Cover Check, Fix covers and the Folder Sync log. The scan and the log only read; Fix covers
//! writes only cover files, after the preview was confirmed, and keeps the old files for Undo.

use crate::state::{blocking, lock, log, AppState};
use podsync_core::cover::Profile;
use podsync_core::covercheck::{self, CoverScan};
use podsync_core::coverfix::{self, CoverPlan, CoverReport, CoverRequest};
use podsync_core::coverstate::CoverState;
use podsync_core::folderlog::{self, FolderSyncLog};
use podsync_core::library::Library;
use podsync_core::sync::{Phase, SyncProgress};
use serde::{Deserialize, Serialize};
use std::sync::atomic::Ordering;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager};

fn ipod_library(state: &AppState) -> Result<Library, String> {
    lock(&state.ipod)?
        .clone()
        .ok_or_else(|| "Scan the iPod first.".to_string())
}

/// What the Folder Sync log on the iPod says. With `ack`, the user said they ran the import, so
/// PodSync stops waiting for it.
#[tauri::command]
pub async fn folder_sync_log(app: AppHandle, ack: bool) -> Result<FolderSyncLog, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let lib = ipod_library(&state)?;
        let found = folderlog::read(&lib.root);
        if ack {
            let file = state.paths.cover_state_file();
            let mut covers = CoverState::load(&file);
            covers.checked();
            covers.save(&file)?;
            log(
                &app,
                if found.found {
                    "Read the Folder Sync log of the last run."
                } else {
                    folderlog::NOT_FOUND
                },
            );
        }
        Ok(found)
    })
    .await
}

#[derive(Debug, Clone, Serialize)]
pub struct ScanProgress {
    pub done: usize,
    pub total: usize,
}

/// Reads every album's cover and the Folder Sync log. Writes nothing; `cancel_cover_scan` stops it.
#[tauri::command]
pub async fn scan_covers(
    app: AppHandle,
    on_progress: Channel<ScanProgress>,
) -> Result<CoverScan, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let lib = ipod_library(&state)?;
        let found = folderlog::read(&lib.root);
        let covers = CoverState::load(&state.paths.cover_state_file());
        state.cover_cancel.store(false, Ordering::Relaxed);
        Ok(covercheck::scan_covers(
            &lib,
            &covers,
            &found,
            &|f| f.to_string(),
            &state.cover_cancel,
            &mut |done, total| {
                let _ = on_progress.send(ScanProgress { done, total });
            },
        ))
    })
    .await
}

#[tauri::command]
pub fn cancel_cover_scan(app: AppHandle) {
    app.state::<AppState>()
        .cover_cancel
        .store(true, Ordering::Relaxed);
}

/// "Looks wrong on the iPod": kept in PodSync's own settings on this computer, nothing on the iPod.
#[tauri::command]
pub async fn mark_cover(app: AppHandle, folder: String, wrong: bool) -> Result<(), String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let file = state.paths.cover_state_file();
        let mut covers = CoverState::load(&file);
        covers.mark_wrong(&folder, wrong);
        covers.save(&file)?;
        Ok(())
    })
    .await
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverAsk {
    pub album_id: String,
    #[serde(default)]
    pub rewrite: bool,
    /// The cover was rejected or marked as wrong although it meets the requirements.
    #[serde(default)]
    pub force: bool,
    /// None: profile A, or B when A was already written and the cover is still bad.
    pub profile: Option<Profile>,
}

fn requests(lib: &Library, covers: &CoverState, asks: &[CoverAsk]) -> Vec<CoverRequest> {
    asks.iter()
        .map(|a| {
            let folder = lib
                .albums
                .iter()
                .find(|x| x.id == a.album_id)
                .and_then(|x| x.folder.clone())
                .unwrap_or_default();
            CoverRequest {
                album_id: a.album_id.clone(),
                profile: a
                    .profile
                    .unwrap_or_else(|| covers.next_profile(&folder, a.force)),
                rewrite: a.rewrite,
                force: a.force,
            }
        })
        .collect()
}

/// What Fix covers would do. Writes nothing.
#[tauri::command]
pub async fn plan_cover_fixes(app: AppHandle, asks: Vec<CoverAsk>) -> Result<CoverPlan, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let lib = ipod_library(&state)?;
        let source = lock(&state.source)?.clone();
        let covers = CoverState::load(&state.paths.cover_state_file());
        Ok(coverfix::plan_cover_fixes(
            &lib,
            source.as_ref(),
            &requests(&lib, &covers, &asks),
        ))
    })
    .await
}

/// Writes the covers after the user confirmed the preview.
#[tauri::command]
pub async fn apply_cover_fixes(
    app: AppHandle,
    asks: Vec<CoverAsk>,
    on_progress: Channel<podsync_core::sync::SyncProgress>,
) -> Result<CoverReport, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let _writing = state
            .writing
            .try_lock()
            .map_err(|_| "Another task is still running.")?;
        let lib = ipod_library(&state)?;
        if podsync_core::device::inspect_path(&lib.root)?.read_only {
            return Err("The iPod is mounted read-only; PodSync cannot write to it.".into());
        }
        let source = lock(&state.source)?.clone();
        let file = state.paths.cover_state_file();
        let mut covers = CoverState::load(&file);
        let plan =
            coverfix::plan_cover_fixes(&lib, source.as_ref(), &requests(&lib, &covers, &asks));
        state.cancel.store(false, Ordering::Relaxed);
        let mut tracker = podsync_core::progress::Tracker::new();
        let report = coverfix::apply_cover_fixes(
            &plan,
            &state.paths.tag_backups_dir(),
            None,
            &state.cancel,
            &mut |l| log(&app, l),
            &mut |done, total, rel| {
                let _ = on_progress.send(SyncProgress {
                    phase: Phase::Cover,
                    file: rel.to_string(),
                    index: done.saturating_sub(1),
                    count: total,
                    bytes_done: done.saturating_sub(1) as u64,
                    bytes_total: total as u64,
                    convert_index: 0,
                    convert_count: 0,
                    eta_secs: tracker.tick(
                        done.saturating_sub(1) as u64,
                        total as u64,
                        done.saturating_sub(1),
                    ),
                });
            },
        );
        for (folder, profile) in &report.written {
            covers.wrote(folder, *profile);
        }
        covers.save(&file)?;
        Ok(report)
    })
    .await
}

/// The plain-text report for the Copy report button.
#[tauri::command]
pub fn cover_report(scan: CoverScan, log_text: FolderSyncLog) -> String {
    covercheck::report(&scan, &log_text)
}
