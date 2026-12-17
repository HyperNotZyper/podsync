//! Scanning the music library and the iPod.

use crate::state::{blocking, lock, log, AppState};
use podsync_core::fixes;
use podsync_core::library::{
    mark_on_ipod, scan_ipod as core_scan_ipod, scan_sources as core_scan_sources, Library,
    ScanProgress,
};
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
        if lib.errors.is_empty() {
            String::new()
        } else {
            format!(", {} unreadable files", lib.errors.len())
        }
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
pub async fn scan_source(
    app: AppHandle,
    roots: Option<Vec<PathBuf>>,
    on_progress: Channel<ScanProgress>,
) -> Result<Library, String> {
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
            log(
                &app,
                format!(
                    "{} is not there right now (is the drive plugged in?).",
                    missing.display()
                ),
            );
        }
        for e in &lib.errors {
            log(
                &app,
                format!("Could not read {}: {}", e.path.display(), e.message),
            );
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
pub async fn scan_ipod(
    app: AppHandle,
    root: PathBuf,
    on_progress: Channel<ScanProgress>,
) -> Result<Library, String> {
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
        let _writing = state
            .writing
            .try_lock()
            .map_err(|_| "Another task is still running.")?;
        let lib = lock(&state.ipod)?.clone().ok_or("Scan the iPod first.")?;
        let album = lib
            .albums
            .iter()
            .find(|a| a.id == album_id)
            .ok_or("That album is no longer on the iPod.")?;
        let removed = fixes::remove_album(&lib.root, album)?;
        log(
            &app,
            format!(
                "Removed {removed} files of \"{}\" from /Music/{}.",
                album.title,
                album.folder.clone().unwrap_or_default()
            ),
        );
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
        let _writing = state
            .writing
            .try_lock()
            .map_err(|_| "Another task is still running.")?;
        let lib = lock(&state.ipod)?.clone().ok_or("Scan the iPod first.")?;
        let album = lib
            .albums
            .iter()
            .find(|a| a.id == album_id)
            .ok_or("That album is no longer on the iPod.")?;
        let written = fixes::set_ipod_cover(album, source.clone(), replace)?;
        log(
            &app,
            if written {
                format!(
                    "Wrote the cover of /Music/{} from {}.",
                    album.folder.clone().unwrap_or_default(),
                    source.describe()
                )
            } else {
                format!(
                    "Kept the existing cover of /Music/{}.",
                    album.folder.clone().unwrap_or_default()
                )
            },
        );
        Ok(written)
    })
    .await
}

/// The tag changes "Fix track order" would make for an album on the iPod: the numbers in the file
/// names. Writes nothing.
#[tauri::command]
pub fn plan_track_order(
    app: AppHandle,
    album_id: String,
) -> Result<Vec<podsync_core::trackorder::Numbering>, String> {
    let state = app.state::<AppState>();
    let lib = lock(&state.ipod)?;
    let album = lib
        .as_ref()
        .and_then(|l| l.albums.iter().find(|a| a.id == album_id))
        .ok_or("That album is no longer on the iPod.")?;
    Ok(album.order.changes(&album.tracks))
}

/// Writes the track numbers from the file names into the songs of an album on the iPod, with a
/// backup of the old tags that can be undone. The GUI shows the preview and asks first.
#[tauri::command]
pub async fn fix_track_order(
    app: AppHandle,
    album_id: String,
    on_progress: Channel<podsync_core::sync::SyncProgress>,
) -> Result<podsync_core::tags::TagOutcome, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let _writing = state
            .writing
            .try_lock()
            .map_err(|_| "Another task is still running.")?;
        let lib = lock(&state.ipod)?.clone().ok_or("Scan the iPod first.")?;
        let album = lib
            .albums
            .iter()
            .find(|a| a.id == album_id)
            .ok_or("That album is no longer on the iPod.")?;
        let changes = album.order.changes(&album.tracks);
        if changes.is_empty() {
            return Err("The file names give no track numbers to write.".into());
        }
        let edits: Vec<_> = changes.iter().map(|n| (n.path.clone(), n.edit())).collect();
        let subject =
            podsync_core::fixplan::subject_of_paths(album, changes.iter().map(|n| &n.path));
        let description = format!("Track numbers of \"{subject}\" from the file names");
        let outcome =
            super::tags::run_tags(&app, &edits, &description, Some(&lib.root), &on_progress)?;
        log(
            &app,
            format!(
                "Wrote track numbers from the file names for {} of {} songs of \"{}\".{}",
                outcome.done,
                outcome.total,
                subject,
                super::tags::backup_note(&outcome)
            ),
        );
        Ok(outcome)
    })
    .await
}

/// What is wrong with an album and what would fix it. Writes nothing. `side` is "ipod" for an
/// album on the iPod or "source" for a new one.
#[tauri::command]
pub async fn plan_album_fixes(
    app: AppHandle,
    album_id: String,
    side: podsync_core::fixplan::Side,
) -> Result<podsync_core::fixplan::FixPlan, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let ipod = lock(&state.ipod)?.clone();
        let source = lock(&state.source)?.clone();
        let (lib, root) = match side {
            podsync_core::fixplan::Side::Ipod => {
                (ipod.as_ref(), ipod.as_ref().map(|l| l.root.clone()))
            }
            podsync_core::fixplan::Side::Source => {
                (source.as_ref(), ipod.as_ref().map(|l| l.root.clone()))
            }
        };
        let album = lib
            .and_then(|l| l.albums.iter().find(|a| a.id == album_id))
            .ok_or("That album is no longer in the library; press Refresh.")?;
        let installed = root
            .as_ref()
            .filter(|r| r.join("Reprise/Extensions").is_dir())
            .map(|r| podsync_core::checks::installed_extensions(r));
        let source_cover = music_folder_cover(source.as_ref(), album);
        Ok(podsync_core::fixplan::plan_fixes(
            album,
            side,
            root.as_deref(),
            installed.as_ref(),
            source_cover.as_deref(),
        ))
    })
    .await
}

/// The cover.jpg the music folder has for the same album (same artist and title), for an
/// iPod copy that has none.
fn music_folder_cover(
    source: Option<&podsync_core::library::Library>,
    album: &podsync_core::library::Album,
) -> Option<std::path::PathBuf> {
    podsync_core::fixall::music_folder_cover(source, album)
}

/// What "Fix all" would do for every album with a warning on the iPod. Writes nothing.
#[tauri::command]
pub async fn plan_fix_all(
    app: AppHandle,
    playable: podsync_core::fixall::Playable,
) -> Result<podsync_core::fixall::BatchPlan, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let ipod = lock(&state.ipod)?.clone().ok_or("Scan the iPod first.")?;
        let source = lock(&state.source)?.clone();
        Ok(podsync_core::fixall::plan_fix_all(
            &ipod,
            source.as_ref(),
            playable,
        ))
    })
    .await
}

/// Runs "Fix all" for the albums the user saw in the preview, one at a time. `cancel_sync` stops it
/// after the album in hand.
#[tauri::command]
pub async fn apply_fix_all(
    app: AppHandle,
    album_ids: Vec<String>,
    playable: podsync_core::fixall::Playable,
    on_progress: Channel<podsync_core::sync::SyncProgress>,
) -> Result<podsync_core::fixall::BatchReport, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let _writing = state
            .writing
            .try_lock()
            .map_err(|_| "Another task is still running.")?;
        let lib = lock(&state.ipod)?.clone().ok_or("Scan the iPod first.")?;
        if podsync_core::device::inspect_path(&lib.root)?.read_only {
            return Err("The iPod is mounted read-only; PodSync cannot write to it.".into());
        }
        let source = lock(&state.source)?.clone();
        state
            .cancel
            .store(false, std::sync::atomic::Ordering::Relaxed);
        let report = podsync_core::fixall::apply_fix_all(
            &lib,
            source.as_ref(),
            &album_ids,
            playable,
            &state.paths.tag_backups_dir(),
            &state.cancel,
            &mut |l| log(&app, l),
            &mut |p| {
                let _ = on_progress.send(p);
            },
        );
        let mut cache = lock(&state.cache)?;
        for r in &report.results {
            if let Some(album) = lib.albums.iter().find(|a| a.id == r.album_id) {
                for t in &album.tracks {
                    cache.forget(&t.path);
                    cache.forget(&t.path.with_extension("flac"));
                }
            }
        }
        log(
            &app,
            format!(
                "Fix all: {} of {} fixed{}{}.",
                report.succeeded(),
                report.results.len(),
                if report.failed() > 0 {
                    format!(", {} failed", report.failed())
                } else {
                    String::new()
                },
                if report.cancelled {
                    format!(", stopped ({} not started)", report.not_started)
                } else {
                    String::new()
                }
            ),
        );
        Ok(report)
    })
    .await
}

/// Carries out the fixes the user ticked for an album on the iPod. Progress goes to
/// `on_progress`; `cancel_sync` stops it. One tag backup covers all tag changes (Undo).
#[tauri::command]
pub async fn apply_album_fixes(
    app: AppHandle,
    album_id: String,
    choices: Vec<podsync_core::fixplan::Choice>,
    on_progress: Channel<podsync_core::sync::SyncProgress>,
) -> Result<podsync_core::fixplan::FixReport, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let _writing = state
            .writing
            .try_lock()
            .map_err(|_| "Another task is still running.")?;
        let lib = lock(&state.ipod)?.clone().ok_or("Scan the iPod first.")?;
        if podsync_core::device::inspect_path(&lib.root)?.read_only {
            return Err("The iPod is mounted read-only; PodSync cannot write to it.".into());
        }
        let album = lib
            .albums
            .iter()
            .find(|a| a.id == album_id)
            .ok_or("That album is no longer on the iPod.")?;
        let installed = lib
            .root
            .join("Reprise/Extensions")
            .is_dir()
            .then(|| podsync_core::checks::installed_extensions(&lib.root));
        let source_cover = music_folder_cover(lock(&state.source)?.as_ref(), album);
        let plan = podsync_core::fixplan::plan_fixes(
            album,
            podsync_core::fixplan::Side::Ipod,
            Some(&lib.root),
            installed.as_ref(),
            source_cover.as_deref(),
        );
        state
            .cancel
            .store(false, std::sync::atomic::Ordering::Relaxed);
        log(
            &app,
            format!(
                "Fixing \"{}\": {} chosen.",
                podsync_core::fixplan::subject_for_choices(album, &plan, &choices),
                choices.len()
            ),
        );
        let report = podsync_core::fixplan::apply_fixes(
            &lib.root,
            album,
            &plan,
            &choices,
            &state.paths.tag_backups_dir(),
            &state.cancel,
            &mut |l| log(&app, l),
            &mut |p| {
                let _ = on_progress.send(p);
            },
        )?;
        let mut cache = lock(&state.cache)?;
        for t in &album.tracks {
            cache.forget(&t.path);
            cache.forget(&t.path.with_extension("flac"));
        }
        Ok(report)
    })
    .await
}

/// The songs of an album on the iPod that a "Lower quality" action is about: the ticked ones,
/// or all of them.
fn songs_for_quality<'a>(
    album: &'a podsync_core::library::Album,
    paths: &[PathBuf],
) -> Vec<&'a podsync_core::media::TrackInfo> {
    album
        .tracks
        .iter()
        .filter(|t| paths.is_empty() || paths.contains(&t.path))
        .collect()
}

/// What "Lower quality to save battery" would do for an album (or some of its songs) on the iPod.
/// The new files are built from the originals in the music folder. Writes nothing.
#[tauri::command]
pub async fn plan_lower_quality(
    app: AppHandle,
    album_id: String,
    paths: Vec<PathBuf>,
) -> Result<podsync_core::lowerq::LowerPlan, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let lib = lock(&state.ipod)?.clone().ok_or("Scan the iPod first.")?;
        let source = lock(&state.source)?.clone().ok_or(
            "Scan your music folder first: the new files are built from the originals there.",
        )?;
        let album = lib
            .albums
            .iter()
            .find(|a| a.id == album_id)
            .ok_or("That album is no longer on the iPod.")?;
        let tracks = songs_for_quality(album, &paths);
        Ok(podsync_core::lowerq::plan_lower_quality(
            &lib.root,
            &album.title,
            &tracks,
            &source,
        ))
    })
    .await
}

/// Carries out the plan from `plan_lower_quality` after the user confirmed it. Progress goes to
/// `on_progress`; `cancel_sync` stops it.
#[tauri::command]
pub async fn apply_lower_quality(
    app: AppHandle,
    album_id: String,
    paths: Vec<PathBuf>,
    on_progress: Channel<podsync_core::sync::SyncProgress>,
) -> Result<podsync_core::lowerq::LowerReport, String> {
    use podsync_core::sync::{Phase, SyncProgress};
    blocking(move || {
        let state = app.state::<AppState>();
        let _writing = state
            .writing
            .try_lock()
            .map_err(|_| "Another task is still running.")?;
        let lib = lock(&state.ipod)?.clone().ok_or("Scan the iPod first.")?;
        let source = lock(&state.source)?.clone().ok_or(
            "Scan your music folder first: the new files are built from the originals there.",
        )?;
        if podsync_core::device::inspect_path(&lib.root)?.read_only {
            return Err("The iPod is mounted read-only; PodSync cannot write to it.".into());
        }
        let album = lib
            .albums
            .iter()
            .find(|a| a.id == album_id)
            .ok_or("That album is no longer on the iPod.")?;
        let tracks = songs_for_quality(album, &paths);
        let plan =
            podsync_core::lowerq::plan_lower_quality(&lib.root, &album.title, &tracks, &source);
        state
            .cancel
            .store(false, std::sync::atomic::Ordering::Relaxed);
        let sizes: Vec<u64> = plan.items.iter().map(|i| i.size_now).collect();
        let total: u64 = sizes.iter().sum();
        let n = plan.items.len();
        let mut tracker = podsync_core::progress::Tracker::new();
        let report = podsync_core::lowerq::apply_lower_quality(
            &lib.root,
            &plan,
            &tracks,
            &state.cancel,
            &mut |l| log(&app, l),
            &mut |i, count, fraction| {
                let before: u64 = sizes[..i.saturating_sub(1)].iter().sum();
                let current = (sizes.get(i.saturating_sub(1)).copied().unwrap_or(0) as f64
                    * fraction as f64) as u64;
                let _ = on_progress.send(SyncProgress {
                    phase: Phase::Convert,
                    file: String::new(),
                    index: i.saturating_sub(1),
                    count,
                    bytes_done: before + current,
                    bytes_total: total,
                    convert_index: i,
                    convert_count: n,
                    eta_secs: tracker.tick(before + current, total, i.saturating_sub(1)),
                });
            },
        );
        let mut cache = lock(&state.cache)?;
        for item in &plan.items {
            cache.forget(&item.ipod);
            cache.forget(&item.ipod.with_extension("flac"));
        }
        log(
            &app,
            format!(
                "Lowered the quality of {} of {} songs of \"{}\"{}.",
                report.done,
                report.total,
                report.subject,
                if report.cancelled {
                    " (stopped early)"
                } else {
                    ""
                }
            ),
        );
        Ok(report)
    })
    .await
}
