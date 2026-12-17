//! What the app keeps between commands.

use podsync_core::cache::ScanCache;
use podsync_core::library::Library;
use podsync_core::log::SyncLog;
use podsync_core::paths::AppPaths;
use podsync_core::settings::Settings;
use serde::Serialize;
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};

pub struct AppState {
    pub paths: AppPaths,
    pub settings: Mutex<Settings>,
    pub cache: Mutex<ScanCache>,
    pub source: Mutex<Option<Library>>,
    pub ipod: Mutex<Option<Library>>,
    /// The sync preview last shown, which Sync runs.
    pub plan: Mutex<Option<podsync_core::plan::SyncPlan>>,
    /// Held while something writes to the iPod or to music files.
    pub writing: Mutex<()>,
    pub cancel: AtomicBool,
    /// Stops the Cover Check scan (which only reads).
    pub cover_cancel: AtomicBool,
    /// Whether the window has focus; watching the music folders pauses when it has not.
    pub focused: AtomicBool,
    /// iPods the user ejected, which must not be mounted again just because they are still listed.
    pub ejected: Mutex<Vec<String>>,
    pub log: SyncLog,
}

impl AppState {
    pub fn new() -> Self {
        let paths = AppPaths::from_env();
        Self {
            settings: Mutex::new(Settings::load(&paths.settings_file())),
            cache: Mutex::new(ScanCache::load(&paths.scan_cache_file())),
            source: Mutex::new(None),
            ipod: Mutex::new(None),
            plan: Mutex::new(None),
            writing: Mutex::new(()),
            cancel: AtomicBool::new(false),
            cover_cancel: AtomicBool::new(false),
            focused: AtomicBool::new(true),
            ejected: Mutex::new(Vec::new()),
            log: SyncLog::new(&paths.logs_dir()),
            paths,
        }
    }
}

#[derive(Clone, Serialize)]
pub struct LogLine {
    pub line: String,
}

/// Writes a line to the log file and shows it in the Sync Log panel.
pub fn log(app: &AppHandle, message: impl AsRef<str>) {
    let state = app.state::<AppState>();
    let line = state.log.write(message.as_ref());
    let _ = app.emit("log", LogLine { line });
}

/// Turns a poisoned lock into an error message instead of a panic.
pub fn lock<T>(m: &Mutex<T>) -> Result<std::sync::MutexGuard<'_, T>, String> {
    m.lock()
        .map_err(|_| "Internal state is damaged; restart PodSync.".to_string())
}

/// Runs blocking work off the main thread so the window never hangs.
pub async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
}
