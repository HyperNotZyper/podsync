//! Settings, the log, covers for display and About.

use crate::state::{blocking, lock, log, AppState};
use base64::Engine;
use podsync_core::plan::CoverSource;
use podsync_core::settings::Settings;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Mutex;
use tauri::{AppHandle, Manager, State};

#[tauri::command]
pub fn get_settings(state: State<AppState>) -> Result<Settings, String> {
    Ok(lock(&state.settings)?.clone())
}

#[tauri::command]
pub fn save_settings(state: State<AppState>, settings: Settings) -> Result<(), String> {
    settings.save(&state.paths.settings_file())?;
    *lock(&state.settings)? = settings;
    Ok(())
}

#[tauri::command]
pub fn log_line(app: AppHandle, message: String) {
    log(&app, message);
}

#[tauri::command]
pub fn open_log_folder(app: AppHandle, state: State<AppState>) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let dir = state.paths.logs_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    app.opener()
        .open_path(dir.to_string_lossy(), None::<&str>)
        .map_err(|e| e.to_string())
}

#[derive(Serialize)]
pub struct About {
    version: &'static str,
    license: &'static str,
    log_file: String,
}

#[tauri::command]
pub fn about(state: State<AppState>) -> About {
    About {
        version: env!("CARGO_PKG_VERSION"),
        license: include_str!("../../../COPYING"),
        log_file: state.log.file_for_today().display().to_string(),
    }
}

/// Small JPEG previews as data URLs, kept for the session.
#[derive(Default)]
pub struct CoverCache(pub Mutex<HashMap<String, Option<String>>>);

#[tauri::command]
pub async fn cover_image(
    app: AppHandle,
    source: CoverSource,
    size: u32,
) -> Result<Option<String>, String> {
    // The file's size and time are part of the key, so a changed cover shows.
    let path = match &source {
        CoverSource::File { path } | CoverSource::Track { path } => path.clone(),
    };
    let stamp = std::fs::metadata(&path)
        .map(|m| format!("{}:{:?}", m.len(), m.modified().ok()))
        .unwrap_or_default();
    let key = format!("{source:?}@{size}@{stamp}");
    if let Some(hit) = lock(&app.state::<CoverCache>().0)?.get(&key) {
        return Ok(hit.clone());
    }
    let size = size.clamp(32, 640);
    let url = blocking(move || {
        Ok(source.load().ok().and_then(|data| {
            podsync_core::cover::thumbnail(&data, size)
                .ok()
                .map(|jpeg| {
                    format!(
                        "data:image/jpeg;base64,{}",
                        base64::engine::general_purpose::STANDARD.encode(jpeg)
                    )
                })
        }))
    })
    .await?;
    lock(&app.state::<CoverCache>().0)?.insert(key, url.clone());
    Ok(url)
}
