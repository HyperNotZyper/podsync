//! Planning and running a sync.

use crate::state::{blocking, lock, log, AppState};
use podsync_core::device;
use podsync_core::plan::{plan_sync as core_plan, SyncOptions, SyncPlan};
use podsync_core::sync::{execute, SyncProgress, SyncReport};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager};

/// The preview of a sync. Writes nothing.
#[tauri::command]
pub async fn plan_sync(
    app: AppHandle,
    root: PathBuf,
    album_ids: Vec<String>,
    options: SyncOptions,
) -> Result<SyncPlan, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let source = lock(&state.source)?
            .clone()
            .ok_or("Scan your music first.")?;
        let ipod = lock(&state.ipod)?
            .clone()
            .filter(|l| l.root == root)
            .ok_or("Scan the iPod first.")?;
        let albums: Vec<_> = source
            .albums
            .into_iter()
            .filter(|a| album_ids.contains(&a.id))
            .collect();
        if albums.is_empty() {
            return Err("Choose at least one album.".into());
        }
        let (_, free) = device::space(&root)?;
        let plan = core_plan(&root, &albums, &ipod, free, &options);
        *lock(&state.plan)? = Some(plan.clone());
        Ok(plan)
    })
    .await
}

/// Runs the plan last shown to the user.
#[tauri::command]
pub async fn run_sync(
    app: AppHandle,
    on_progress: Channel<SyncProgress>,
) -> Result<SyncReport, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let _writing = state
            .writing
            .try_lock()
            .map_err(|_| "Another task is still running.")?;
        let plan = lock(&state.plan)?.take().ok_or("Preview the sync first.")?;
        let info = device::inspect_path(&plan.ipod_root)?;
        if info.read_only {
            return Err("The iPod is mounted read-only; PodSync cannot write to it.".into());
        }
        if !plan.enough_space {
            return Err(plan.warnings.join(" "));
        }
        state.cancel.store(false, Ordering::Relaxed);
        let backups = state.paths.tag_backups_dir();
        let report = execute(
            &plan,
            &backups,
            &state.cancel,
            &mut |line| log(&app, line),
            &mut |p| {
                let _ = on_progress.send(p);
            },
        );
        let mut cache = lock(&state.cache)?;
        for album in &plan.albums {
            for copy in &album.copies {
                cache.forget(&copy.dest);
            }
        }
        Ok(report)
    })
    .await
}

#[tauri::command]
pub fn cancel_sync(app: AppHandle) {
    app.state::<AppState>()
        .cancel
        .store(true, Ordering::Relaxed);
    log(&app, "Cancel requested.");
}
