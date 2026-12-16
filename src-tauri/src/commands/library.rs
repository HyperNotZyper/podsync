//! Scanning the music library and the iPod.

use crate::state::{blocking, lock, log, AppState};
use podsync_core::fixes;
use podsync_core::library::{mark_on_ipod, scan_ipod as core_scan_ipod, scan_sources as core_scan_sources, Library, ScanProgress};
use std::path::PathBuf;
use std::time::Instant;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager};

fn summary(lib: &Library, started: Instant) -> String {
    format!(
        "{} albums, {} tracks ({} from cache) in {:.1} s{}",
        lib.albums.len(),
        lib.track_count,
        lib.cached,
        started.elapsed().as_secs_f32(),
        if lib.errors.is_empty() { String::new() } else { format!(", {} unreadable files", lib.errors.len()) }
    )
}

/// The well-known places that hold music, with how many files and bytes each has.
#[tauri::command]
pub async fn find_music_folders() -> Result<Vec<podsync_core::discover::Candidate>, String> {
    blocking(|| Ok(podsync_core::discover::find_music_folders())).await
}

/// Scans the music folders (all together) and marks what is already on the iPod. The folders are
/// remembered; `None` rescans the remembered ones.
#[tauri::command]
pub async fn scan_source(app: AppHandle, roots: Option<Vec<PathBuf>>, on_progress: Channel<ScanProgress>) -> Result<Library, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let roots = match roots {
            Some(roots) => roots,
            None => lock(&state.settings)?.source_dirs.clone(),
        };
        if roots.is_empty() {
            return Err("Choose your music folder first.".into());
        }
        {
            let mut settings = lock(&state.settings)?;
            if settings.source_dirs != roots || !settings.sources_chosen {
                settings.source_dirs = roots.clone();
                settings.sources_chosen = true;
                let _ = settings.save(&state.paths.settings_file());
            }
        }
        let shown: Vec<String> = roots.iter().map(|r| r.display().to_string()).collect();
        log(&app, format!("Scanning music in {}…", shown.join(", ")));
        let started = Instant::now();
        let mut lib = {
            let mut cache = lock(&state.cache)?;
            let lib = core_scan_sources(&roots, &mut cache, &mut |p| {
                let _ = on_progress.send(p);
            });
            for root in &lib.roots {
                cache.prune(root);
            }
            let _ = cache.save(&state.paths.scan_cache_file());
            lib
        };
        for missing in &lib.missing {
            log(&app, format!("{} is not there right now (is the drive plugged in?).", missing.display()));
        }
        for e in &lib.errors {
            log(&app, format!("Could not read {}: {}", e.path.display(), e.message));
        }
        if let Some(ipod) = lock(&state.ipod)?.as_ref() {
            mark_on_ipod(&mut lib.albums, ipod);
        }
        log(&app, format!("Music scanned: {}.", summary(&lib, started)));
        *lock(&state.source)? = Some(lib.clone());
        Ok(lib)
    })
    .await
}

/// Scans /Music on the iPod.
#[tauri::command]
pub async fn scan_ipod(app: AppHandle, root: PathBuf, on_progress: Channel<ScanProgress>) -> Result<Library, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        log(&app, format!("Scanning the iPod at {}…", root.display()));
        let started = Instant::now();
        let lib = {
            let mut cache = lock(&state.cache)?;
            let lib = core_scan_ipod(&root, &mut cache, &mut |p| {
                let _ = on_progress.send(p);
            });
            cache.prune(&root.join("Music"));
            let _ = cache.save(&state.paths.scan_cache_file());
            lib
        };
        log(&app, format!("iPod scanned: {}.", summary(&lib, started)));
        if let Some(source) = lock(&state.source)?.as_mut() {
            mark_on_ipod(&mut source.albums, &lib);
        }
        *lock(&state.ipod)? = Some(lib.clone());
        Ok(lib)
    })
    .await
}

/// The library as last scanned, with up-to-date "On iPod" marks.
#[tauri::command]
pub fn source_library(app: AppHandle) -> Result<Option<Library>, String> {
    Ok(lock(&app.state::<AppState>().source)?.clone())
}

/// Deletes an album from the iPod. The GUI confirms first.
#[tauri::command]
pub async fn remove_ipod_album(app: AppHandle, album_id: String) -> Result<usize, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let _writing = state.writing.try_lock().map_err(|_| "Another task is still running.")?;
        let lib = lock(&state.ipod)?.clone().ok_or("Scan the iPod first.")?;
        let album = lib.albums.iter().find(|a| a.id == album_id).ok_or("That album is no longer on the iPod.")?;
        let removed = fixes::remove_album(&lib.root, album)?;
        log(&app, format!("Removed {removed} files of \"{}\" from /Music/{}.", album.title, album.folder.clone().unwrap_or_default()));
        Ok(removed)
    })
    .await
}

/// Sets the cover.jpg of an album on the iPod.
#[tauri::command]
pub async fn set_ipod_cover(
    app: AppHandle,
    album_id: String,
    source: podsync_core::plan::CoverSource,
    replace: bool,
) -> Result<bool, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let _writing = state.writing.try_lock().map_err(|_| "Another task is still running.")?;
        let lib = lock(&state.ipod)?.clone().ok_or("Scan the iPod first.")?;
        let album = lib.albums.iter().find(|a| a.id == album_id).ok_or("That album is no longer on the iPod.")?;
        let written = fixes::set_ipod_cover(album, source.clone(), replace)?;
        log(
            &app,
            if written {
                format!("Wrote the cover of /Music/{} from {}.", album.folder.clone().unwrap_or_default(), source.describe())
            } else {
                format!("Kept the existing cover of /Music/{}.", album.folder.clone().unwrap_or_default())
            },
        );
        Ok(written)
    })
    .await
}

/// The tag changes "Fix track order" would make for an album on the iPod: the numbers in the file
/// names. Writes nothing.
#[tauri::command]
pub fn plan_track_order(app: AppHandle, album_id: String) -> Result<Vec<podsync_core::trackorder::Numbering>, String> {
    let state = app.state::<AppState>();
    let lib = lock(&state.ipod)?;
    let album = lib.as_ref().and_then(|l| l.albums.iter().find(|a| a.id == album_id)).ok_or("That album is no longer on the iPod.")?;
    Ok(album.order.changes(&album.tracks))
}

/// Writes the track numbers from the file names into the songs of an album on the iPod, with a
/// backup of the old tags that can be undone. The GUI shows the preview and asks first.
#[tauri::command]
pub async fn fix_track_order(app: AppHandle, album_id: String) -> Result<podsync_core::tags::TagBackup, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let _writing = state.writing.try_lock().map_err(|_| "Another task is still running.")?;
        let lib = lock(&state.ipod)?.clone().ok_or("Scan the iPod first.")?;
        let album = lib.albums.iter().find(|a| a.id == album_id).ok_or("That album is no longer on the iPod.")?;
        let changes = album.order.changes(&album.tracks);
        if changes.is_empty() {
            return Err("The file names give no track numbers to write.".into());
        }
        let edits: Vec<_> = changes.iter().map(|n| (n.path.clone(), n.edit())).collect();
        let backup = podsync_core::tags::apply_with_backup(&edits, &state.paths.tag_backups_dir(), &format!("Track numbers of \"{}\" from the file names", album.title))?;
        let mut cache = lock(&state.cache)?;
        for (p, _) in &edits {
            cache.forget(p);
        }
        log(&app, format!("Wrote track numbers from the file names for {} songs of \"{}\" (backup {}).", edits.len(), album.title, backup.id));
        Ok(backup)
    })
    .await
}
