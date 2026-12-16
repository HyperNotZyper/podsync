//! Background watchers: iPods being plugged in, mounted and removed, and changes in the music
//! folders.

use crate::state::{lock, log, AppState};
use notify::{EventKind, RecursiveMode, Watcher};
use podsync_core::device;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

#[derive(Clone, Serialize)]
pub struct MountProblem {
    pub device: String,
    pub message: String,
}

/// Notices iPods being plugged in or removed by polling the mount table (or the drive letters),
/// and mounts a connected but unmounted iPod through udisks.
pub fn start_devices(app: AppHandle) {
    std::thread::spawn(move || {
        let mut known: Vec<PathBuf> = Vec::new();
        let mut stamp = String::new();
        let mut tried: Vec<String> = Vec::new();
        loop {
            let now = device::block_device_stamp();
            if now != stamp {
                stamp = now;
                mount_connected(&app, &mut tried);
            }
            let mut roots: Vec<PathBuf> =
                device::find_ipods().into_iter().map(|m| m.root).collect();
            roots.sort();
            if roots != known {
                let added: Vec<_> = roots.iter().filter(|r| !known.contains(r)).collect();
                let removed: Vec<_> = known.iter().filter(|r| !roots.contains(r)).collect();
                for r in &added {
                    log(&app, format!("iPod connected at {}.", r.display()));
                }
                for r in &removed {
                    log(&app, format!("iPod removed from {}.", r.display()));
                }
                let _ = app.emit("devices-changed", device::detect());
                known = roots;
            }
            std::thread::sleep(Duration::from_millis(1500));
        }
    });
}

/// Mounts iPods that are plugged in but not mounted, once per plug-in, and says so when it
/// fails. On Linux this goes through UDisks2 on the D-Bus and only when "Mount my iPod
/// automatically" is on; the Device screen has a Mount button either way.
#[cfg(target_os = "linux")]
fn mount_connected(app: &AppHandle, tried: &mut Vec<String>) {
    use podsync_core::udisks::{find_ipods, mount_ipod};
    let state = app.state::<AppState>();
    if !lock(&state.settings).is_ok_and(|s| s.auto_mount) {
        return;
    }
    let ud = crate::udisks_dbus::ZbusUdisks;
    let Ok(found) = find_ipods(&ud) else { return };
    let waiting: Vec<_> = found.into_iter().filter(|f| f.can_mount()).collect();
    tried.retain(|d| waiting.iter().any(|w| w.device.as_ref() == Some(d)));
    for item in waiting {
        let device = item.device.clone().unwrap_or_default();
        if tried.contains(&device) || lock(&state.ejected).is_ok_and(|e| e.contains(&device)) {
            continue;
        }
        tried.push(device.clone());
        log(
            app,
            format!(
                "An iPod is connected but not mounted ({device}); mounting it through udisks2…"
            ),
        );
        match mount_ipod(&ud, &item) {
            Ok(Some(at)) => log(app, format!("Mounted the iPod at {}.", at.display())),
            Ok(None) => {}
            Err(e) => {
                let message = e.message();
                log(app, &message);
                let _ = app.emit("mount-failed", MountProblem { device, message });
            }
        }
    }
}

/// Mounts iPods that are plugged in but not mounted, once per plug-in, and says so when it fails.
#[cfg(not(target_os = "linux"))]
fn mount_connected(app: &AppHandle, tried: &mut Vec<String>) {
    let waiting = device::unmounted_ipods();
    // A device that is gone may come back and should be tried again.
    tried.retain(|d| waiting.iter().any(|w| &w.device == d));
    // The same goes for iPods the user ejected: once one is unplugged it may be mounted again.
    let mounted_now: Vec<String> = device::mounts().into_iter().map(|m| m.device).collect();
    if let Ok(mut ejected) = lock(&app.state::<AppState>().ejected) {
        ejected.retain(|d| waiting.iter().any(|w| &w.device == d) || mounted_now.contains(d));
    }
    for item in waiting {
        if tried.contains(&item.device) {
            continue;
        }
        tried.push(item.device.clone());
        let state = app.state::<AppState>();
        if lock(&state.ejected).is_ok_and(|e| e.contains(&item.device)) {
            continue;
        }
        log(
            app,
            format!(
                "An iPod is connected but not mounted ({}); mounting it…",
                item.device
            ),
        );
        match device::mount(&item.device) {
            Ok(at) => log(app, format!("Mounted the iPod at {}.", at.display())),
            Err(message) => {
                log(app, &message);
                let _ = app.emit(
                    "mount-failed",
                    MountProblem {
                        device: item.device,
                        message,
                    },
                );
            }
        }
    }
}

fn music_event(kind: &EventKind, paths: &[PathBuf]) -> bool {
    let relevant = matches!(
        kind,
        EventKind::Create(_)
            | EventKind::Remove(_)
            | EventKind::Modify(notify::event::ModifyKind::Name(_))
            | EventKind::Modify(notify::event::ModifyKind::Data(_))
    );
    // Folders count too (a new album appears as a folder first), but not hidden ones.
    relevant
        && paths.iter().any(|p| {
            !p.components()
                .any(|c| c.as_os_str().to_string_lossy().starts_with('.'))
                && (podsync_core::media::is_music(p) || p.extension().is_none())
        })
}

fn wanted_folders(app: &AppHandle) -> Vec<PathBuf> {
    let state = app.state::<AppState>();
    let dirs = lock(&state.settings)
        .map(|s| s.source_dirs.clone())
        .unwrap_or_default();
    podsync_core::discover::without_nested(&dirs)
}

/// Watches the music folders and tells the window to rescan when something changed. It waits
/// until the changes stop, does nothing while the window is in the background (and rescans once
/// when it comes back), and notices a folder that disappears (an unplugged drive) or returns.
pub fn start_sources(app: AppHandle) {
    std::thread::spawn(move || {
        let (tx, rx) = mpsc::channel::<()>();
        let mut watcher: Option<notify::RecommendedWatcher> = None;
        let mut watching: Vec<PathBuf> = Vec::new();
        let mut dirty: Option<Instant> = None;
        let mut paused = false;
        loop {
            // Folders that exist right now; a change in this list rebuilds the watcher.
            let present: Vec<PathBuf> = wanted_folders(&app)
                .into_iter()
                .filter(|p| Path::new(p).is_dir())
                .collect();
            if present != watching {
                let returned = present.iter().any(|p| !watching.contains(p));
                watcher = None;
                if !present.is_empty() {
                    let sender = tx.clone();
                    match notify::recommended_watcher(
                        move |event: notify::Result<notify::Event>| {
                            if let Ok(event) = event {
                                if music_event(&event.kind, &event.paths) {
                                    let _ = sender.send(());
                                }
                            }
                        },
                    ) {
                        Ok(mut w) => {
                            for folder in &present {
                                if let Err(e) = w.watch(folder, RecursiveMode::Recursive) {
                                    log(
                                        &app,
                                        format!(
                                            "Cannot watch {} for new music: {e}",
                                            folder.display()
                                        ),
                                    );
                                }
                            }
                            watcher = Some(w);
                        }
                        Err(e) => log(
                            &app,
                            format!("Cannot watch the music folders for changes: {e}"),
                        ),
                    }
                }
                // A folder that came back may have changed while it was away.
                if returned && !watching.is_empty() {
                    dirty = Some(Instant::now());
                }
                watching = present;
            }
            let _keep_alive = &watcher;
            if rx.recv_timeout(Duration::from_millis(700)).is_ok() {
                dirty = Some(Instant::now());
                while rx.try_recv().is_ok() {}
            }
            let focused = app.state::<AppState>().focused.load(Ordering::Relaxed);
            if dirty.is_some_and(|t| t.elapsed() > Duration::from_secs(2)) {
                if focused {
                    dirty = None;
                    log(&app, "The music folders changed; looking for new music…");
                    let _ = app.emit("sources-changed", ());
                } else if !paused {
                    paused = true;
                    log(
                        &app,
                        "The music folders changed; PodSync looks when you come back to it.",
                    );
                }
            }
            if focused {
                paused = false;
            }
        }
    });
}
