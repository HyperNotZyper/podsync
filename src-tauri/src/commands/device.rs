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

/// Every RepriseOS extension, whether it is installed, and what needs it. Read-only. When
/// `PODSYNC_SIMULATE_MISSING_EXTENSIONS` is set, the named ones show as missing.
#[tauri::command]
pub async fn extension_status(
    app: AppHandle,
    root: PathBuf,
) -> Result<podsync_core::extensions::Status, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        // Only the library of the iPod at `root`: a scan of another iPod is never used.
        let ipod = lock(&state.ipod)?.clone().filter(|l| l.root == root);
        let source = lock(&state.source)?.clone();
        let needed = podsync_core::checks::needed_extensions(&root, ipod.as_ref(), source.as_ref());
        let songs = |id: &str| {
            needed
                .iter()
                .find(|n| n.id == id)
                .map(|n| (n.on_ipod, n.in_music))
                .unwrap_or((0, 0))
        };
        Ok(podsync_core::extensions::status(
            &root,
            podsync_core::extensions::simulation(),
            source.is_some(),
            &songs,
        ))
    })
    .await
}

/// Runs the fix of a check. The GUI asks first where a fix moves or renames files.
#[tauri::command]
pub async fn run_fix(app: AppHandle, root: PathBuf, action: String) -> Result<String, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let _writing = state
            .writing
            .try_lock()
            .map_err(|_| "Another task is still running.")?;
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
            "remove-unplayable" => {
                let paths: Vec<PathBuf> = fixes::unplayable_on_ipod(&lib)
                    .iter()
                    .map(|t| t.path.clone())
                    .collect();
                for p in &paths {
                    log(
                        &app,
                        format!(
                            "Removing {} from the iPod (the iPod cannot play it).",
                            p.display()
                        ),
                    );
                }
                let (done, errors) = fixes::remove_tracks(&root, &paths);
                let mut cache = lock(&state.cache)?;
                for p in &paths {
                    cache.forget(p);
                }
                (format!("Removed {done} songs from the iPod."), errors)
            }
            "fix-track-order" => {
                let mut edits = Vec::new();
                for album in &lib.albums {
                    for n in album.order.changes(&album.tracks) {
                        edits.push((n.path.clone(), n.edit()));
                        log(&app, format!("{}: {}", n.file_name, n.describe()));
                    }
                }
                if edits.is_empty() {
                    ("No track numbers to fix.".to_string(), Vec::new())
                } else {
                    let backup = podsync_core::tags::apply_with_backup(
                        &edits,
                        &state.paths.tag_backups_dir(),
                        "Track numbers from file names",
                    )?; // on the iPod
                    let mut cache = lock(&state.cache)?;
                    for (p, _) in &edits {
                        cache.forget(p);
                    }
                    (
                        format!(
                            "Wrote track numbers for {} songs (backup {}; undo it in the Library).",
                            edits.len(),
                            backup.id
                        ),
                        Vec::new(),
                    )
                }
            }
            "rename-artworkdb" => {
                let target = artwork::rename_artwork_db(&root)?;
                (
                    format!(
                        "Renamed ArtworkDB to {}.",
                        target.file_name().unwrap_or_default().to_string_lossy()
                    ),
                    Vec::new(),
                )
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
            Err(format!(
                "{message} {} problems; see the Sync Log.",
                errors.len()
            ))
        }
    })
    .await
}

/// Replaces the songs on the iPod that it cannot play by converted FLAC copies. The GUI asks
/// first. Cancel with `cancel_sync`.
#[tauri::command]
pub async fn convert_unplayable(
    app: AppHandle,
    root: PathBuf,
    on_progress: tauri::ipc::Channel<podsync_core::sync::SyncProgress>,
) -> Result<String, String> {
    use podsync_core::sync::{Phase, SyncProgress};
    blocking(move || {
        let state = app.state::<AppState>();
        let _writing = state
            .writing
            .try_lock()
            .map_err(|_| "Another task is still running.")?;
        let lib = lock(&state.ipod)?
            .clone()
            .filter(|l| l.root == root)
            .ok_or("Scan the iPod first.")?;
        if device::inspect_path(&root)?.read_only {
            return Err("The iPod is mounted read-only; PodSync cannot write to it.".into());
        }
        let mode = if lock(&state.settings)?.save_battery {
            podsync_core::convert::Mode::SaveBattery
        } else {
            podsync_core::convert::Mode::Unplayable
        };
        let items = fixes::plan_convert_on_ipod(&root, &lib, mode);
        state
            .cancel
            .store(false, std::sync::atomic::Ordering::Relaxed);
        log(
            &app,
            format!("Converting {} songs on the iPod…", items.len()),
        );
        let mut tracker = podsync_core::progress::Tracker::new();
        let (done, errors, cancelled) = fixes::convert_on_ipod(
            &items,
            &state.cancel,
            &mut |line| log(&app, line),
            &mut |n, count, fraction| {
                // Every song counts the same here: the speed is songs per second.
                let done = ((n - 1) as f64 + fraction as f64) * 1000.0;
                let _ = on_progress.send(SyncProgress {
                    phase: Phase::Convert,
                    file: String::new(),
                    index: n - 1,
                    count,
                    bytes_done: done as u64,
                    bytes_total: count as u64 * 1000,
                    convert_index: n,
                    convert_count: count,
                    eta_secs: tracker.tick(done as u64, count as u64 * 1000, n - 1),
                });
            },
        );
        let mut cache = lock(&state.cache)?;
        for item in &items {
            cache.forget(&item.original);
            cache.forget(&item.dest);
        }
        let message = format!(
            "Converted {done} songs{}.",
            if cancelled {
                " before you cancelled"
            } else {
                ""
            }
        );
        for e in &errors {
            log(&app, format!("Fix problem: {e}"));
        }
        log(&app, &message);
        if errors.is_empty() {
            Ok(message)
        } else {
            Err(format!(
                "{message} {} problems; see the Sync Log.",
                errors.len()
            ))
        }
    })
    .await
}

/// What UDisks2 says about iPods: whether it is there at all, and the iPods it sees with their
/// mount state. Read-only. Without UDisks2 (or off Linux) `available` is false and the Device
/// screen hides its Mount and Eject buttons.
#[tauri::command]
pub async fn udisks_status() -> Result<UdisksStatus, String> {
    blocking(|| {
        #[cfg(target_os = "linux")]
        {
            let ud = crate::udisks_dbus::ZbusUdisks;
            Ok(match podsync_core::udisks::find_ipods(&ud) {
                Ok(ipods) => UdisksStatus {
                    supported: true,
                    available: true,
                    ipods,
                    hint: None,
                },
                Err(e) => UdisksStatus {
                    supported: true,
                    available: false,
                    ipods: Vec::new(),
                    hint: Some(e.message()),
                },
            })
        }
        #[cfg(not(target_os = "linux"))]
        Ok(UdisksStatus {
            supported: false,
            available: false,
            ipods: Vec::new(),
            hint: None,
        })
    })
    .await
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UdisksStatus {
    /// Linux: PodSync mounts and ejects through udisks2.
    pub supported: bool,
    pub available: bool,
    pub ipods: Vec<podsync_core::udisks::FoundIpod>,
    pub hint: Option<String>,
}

/// Mounts the iPod the Device screen offered, through UDisks2. Never forces anything and never
/// asks for administrator rights; a refusal is returned as a message.
#[tauri::command]
pub async fn mount_ipod_now(app: AppHandle, drive: String) -> Result<String, String> {
    blocking(move || {
        #[cfg(target_os = "linux")]
        {
            use podsync_core::udisks::{find_ipods, mount_ipod};
            let ud = crate::udisks_dbus::ZbusUdisks;
            let found = find_ipods(&ud).map_err(|e| e.message())?;
            let item = found
                .iter()
                .find(|f| f.drive == drive)
                .ok_or("The iPod is not connected any more.")?;
            if item.device.is_none() {
                return Err("PodSync cannot tell which partition holds the music, so it does not mount anything. Mount the iPod with your file manager.".into());
            }
            // A mount the user asks for is not a leftover from an eject.
            if let Some(device) = &item.device {
                lock(&app.state::<AppState>().ejected)?.retain(|d| d != device);
            }
            let at = mount_ipod(&ud, item)
                .map_err(|e| e.message())?
                .ok_or("The iPod could not be mounted.")?;
            log(&app, format!("Mounted the iPod at {}.", at.display()));
            Ok(at.display().to_string())
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (&app, &drive);
            Err("Mounting is only done by PodSync on Linux; your system mounts the iPod itself.".into())
        }
    })
    .await
}

#[tauri::command]
pub async fn eject(app: AppHandle, root: PathBuf) -> Result<(), String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let _writing = state
            .writing
            .try_lock()
            .map_err(|_| "Wait until the current task has finished.")?;
        log(&app, format!("Ejecting the iPod at {}…", root.display()));
        // Remember the partition so the watcher does not mount it again while it is powering off.
        let partition = device::mounts()
            .into_iter()
            .find(|m| m.root == root)
            .map(|m| m.device);
        if let Some(partition) = &partition {
            lock(&state.ejected)?.push(partition.clone());
        }
        eject_now(&root).inspect_err(|e| log(&app, format!("Eject failed: {e}")))?;
        *lock(&state.ipod)? = None;
        log(
            &app,
            "iPod ejected. Folder Sync imports the music on the iPod now.",
        );
        Ok(())
    })
    .await
}

/// Unmounts and ejects. On Linux through UDisks2, without force: a busy iPod is reported and
/// stays as it is. Elsewhere the platform's own way.
fn eject_now(root: &std::path::Path) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        use podsync_core::udisks::{drive_of_mount, eject_ipod};
        let ud = crate::udisks_dbus::ZbusUdisks;
        let drive = drive_of_mount(&ud, root)
            .map_err(|e| e.message())?
            .ok_or("PodSync could not tell that this folder is an iPod's drive, so it does not eject it. Use your file manager.")?;
        // SAFETY: sync(2) has no preconditions.
        unsafe { libc_sync() };
        eject_ipod(&ud, &drive).map_err(|e| e.message())
    }
    #[cfg(not(target_os = "linux"))]
    {
        device::eject(root)
    }
}

#[cfg(target_os = "linux")]
unsafe fn libc_sync() {
    unsafe extern "C" {
        fn sync();
    }
    unsafe { sync() }
}

/// Remembers the iPod for next time.
#[tauri::command]
pub fn remember_ipod(
    state: State<AppState>,
    root: PathBuf,
    id: Option<String>,
) -> Result<(), String> {
    let mut settings = lock(&state.settings)?;
    if settings.last_ipod.as_ref() != Some(&root) || settings.last_ipod_id != id {
        settings.last_ipod = Some(root);
        settings.last_ipod_id = id;
        settings.save(&state.paths.settings_file())?;
    }
    Ok(())
}
