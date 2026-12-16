// Hide the console window in Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    podsync_lib::configure_platform();
    podsync_lib::run()
}
