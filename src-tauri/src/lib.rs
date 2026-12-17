//! PodSync: the Tauri shell around podsync-core.

mod commands;
mod linux_window;
mod state;
#[cfg(target_os = "linux")]
mod udisks_dbus;
mod watcher;

use commands::{covers, device, library, misc, sync, tags};
use tauri::Manager;

/// Graphics and theme settings that must be set before GTK starts.
pub fn configure_platform() {
    linux_window::configure();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(state::AppState::new())
        .manage(misc::CoverCache::default())
        .setup(|app| {
            if let Some(window) = app.get_webview_window("main") {
                window.show()?;
            }
            watcher::start_devices(app.handle().clone());
            watcher::start_sources(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Focused(focused) = event {
                window
                    .state::<state::AppState>()
                    .focused
                    .store(*focused, std::sync::atomic::Ordering::Relaxed);
            }
        })
        .invoke_handler(tauri::generate_handler![
            misc::get_settings,
            misc::save_settings,
            misc::log_line,
            misc::open_log_folder,
            misc::about,
            misc::cover_image,
            device::list_devices,
            device::device_info,
            device::device_checks,
            device::extension_status,
            device::udisks_status,
            device::mount_ipod_now,
            device::run_fix,
            device::convert_unplayable,
            device::eject,
            device::remember_ipod,
            library::find_music_folders,
            library::scan_source,
            library::scan_ipod,
            library::source_library,
            library::remove_ipod_album,
            library::set_ipod_cover,
            library::plan_track_order,
            library::fix_track_order,
            library::plan_album_fixes,
            library::apply_album_fixes,
            covers::folder_sync_log,
            covers::scan_covers,
            covers::cancel_cover_scan,
            covers::mark_cover,
            covers::plan_cover_fixes,
            covers::apply_cover_fixes,
            covers::cover_report,
            library::plan_fix_all,
            library::apply_fix_all,
            tags::undo_many,
            library::plan_lower_quality,
            library::apply_lower_quality,
            sync::plan_sync,
            sync::run_sync,
            sync::cancel_sync,
            tags::edit_tags,
            tags::list_tag_backups,
            tags::undo_tags,
            tags::match_tracks_on,
        ])
        .run(tauri::generate_context!())
        .expect("error while running PodSync");
}
