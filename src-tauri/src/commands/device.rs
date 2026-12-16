//! Finding the iPod, its checks and fixes, and ejecting it.

use crate::state::{blocking, lock, log, AppState};
use podsync_core::checks::{run_checks, Check};
use podsync_core::device::{self, DeviceInfo};
use podsync_core::{artwork, fixes};
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State};

#[tauri::command]
pub async fn list_devices() -> Result<Vec<DeviceInfo>, String> {
    blocking(|| Ok(device::detect())).await
}

/// Information for a folder the user picked by hand.
#[tauri::command]
pub async fn device_info(root: PathBuf) -> Result<DeviceInfo, String> {
    blocking(move || device::inspect_path(&root)).await
}

/// The checks for the Device screen; needs a scanned iPod.
#[tauri::command]
pub async fn device_checks(app: AppHandle, root: PathBuf) -> Result<Vec<Check>, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let ipod = lock(&state.ipod)?;
        let lib = ipod
            .as_ref()
            .filter(|l| l.root == root)
            .ok_or("Scan the iPod first.")?;
        let source = lock(&state.source)?;
        Ok(run_checks(&root, lib, source.as_ref()))
    })
    .await
}

/// Runs the fix of a check. The GUI asks first where a fix moves or renames files.
#[tauri::command]
pub async fn run_fix(app: AppHandle, root: PathBuf, action: String) -> Result<String, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let _writing = state.writing.try_lock().map_err(|_| "Another task is still running.")?;
        let lib = lock(&state.ipod)?
            .clone()
            .filter(|l| l.root == root)
            .ok_or("Scan the iPod first.")?;
        let (message, errors) = match action.as_str() {
            "sort-loose" => {
                let moves = fixes::plan_sort_loose(&root, &lib);
                for m in &moves {
                    log(&app, format!("Moving {} to {}.", m.from.display(), m.rel));
                }
                let (done, errors) = fixes::apply_moves(&moves);
                (format!("Moved {done} files into album folders."), errors)
            }
            "make-covers" => {
                let covers = fixes::plan_missing_covers(&lib);
                let (done, errors) = fixes::write_covers(&covers);
                for c in &covers {
                    log(&app, format!("Cover {} ({}).", c.rel, c.description));
                }
                (format!("Made {done} covers."), errors)
            }
            "convert-covers" => {
                let mut errors = Vec::new();
                let mut done = 0;
                for (folder, file) in fixes::unsafe_covers(&lib) {
                    match fixes::convert_cover(&file) {
                        Ok(_) => {
                            done += 1;
                            log(&app, format!("Converted the cover of /Music/{folder}; the original is kept as .original."));
                        }
                        Err(e) => errors.push(e),
                    }
                }
                (format!("Converted {done} covers."), errors)
            }
            "rename-artworkdb" => {
                let target = artwork::rename_artwork_db(&root)?;
                (format!("Renamed ArtworkDB to {}.", target.file_name().unwrap_or_default().to_string_lossy()), Vec::new())
            }
            other => return Err(format!("Unknown fix {other}.")),
        };
        for e in &errors {
            log(&app, format!("Fix problem: {e}"));
        }
        log(&app, &message);
        if errors.is_empty() {
            Ok(message)
        } else {
            Err(format!("{message} {} problems; see the Sync Log.", errors.len()))
        }
    })
    .await
}

#[tauri::command]
pub async fn eject(app: AppHandle, root: PathBuf) -> Result<(), String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let _writing = state.writing.try_lock().map_err(|_| "Wait until the current task has finished.")?;
        log(&app, format!("Ejecting the iPod at {}…", root.display()));
        // Remember the partition so the watcher does not mount it again while it is powering off.
        let partition = device::mounts().into_iter().find(|m| m.root == root).map(|m| m.device);
        if let Some(partition) = &partition {
            lock(&state.ejected)?.push(partition.clone());
        }
        device::eject(&root).inspect_err(|e| log(&app, format!("Eject failed: {e}")))?;
        *lock(&state.ipod)? = None;
        log(&app, "iPod ejected. Folder Sync imports the music on the iPod now.");
        Ok(())
    })
    .await
}

/// Remembers the iPod for next time.
#[tauri::command]
pub fn remember_ipod(state: State<AppState>, root: PathBuf, id: Option<String>) -> Result<(), String> {
    let mut settings = lock(&state.settings)?;
    if settings.last_ipod.as_ref() != Some(&root) || settings.last_ipod_id != id {
        settings.last_ipod = Some(root);
        settings.last_ipod_id = id;
        settings.save(&state.paths.settings_file())?;
    }
    Ok(())
}
