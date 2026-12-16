//! Linux graphics and theme settings, taken from the RepriseOS Installer (GPL-3.0).
//!
//! PodSync uses the normal system window frame: KDE, GNOME and others draw the title bar and the
//! minimize, maximize and close buttons themselves, with the user's theme. (An earlier version
//! added its own GTK header bar on Wayland; its buttons overlapped under KDE themes.) The
//! installer's AppImage runs GTK with the Adwaita theme in the system's light or dark variant;
//! `configure` does the same when nobody chose a theme.

/// Apply before Tauri/GTK starts threads or creates a display.
pub fn configure() {
    #[cfg(target_os = "linux")]
    {
        // https://v2.tauri.app/develop/debug/linux-graphics/
        let compatibility = std::env::args().any(|arg| arg == "--graphics-compatibility");
        if compatibility && std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
            std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1");
        }
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
            || std::env::var("XDG_SESSION_TYPE").is_ok_and(|v| v == "wayland");
        let nvidia = std::path::Path::new("/proc/driver/nvidia/version").exists();
        if wayland
            && nvidia
            && std::env::var("GDK_BACKEND").ok().as_deref() != Some("x11")
            && std::env::var_os("__NV_DISABLE_EXPLICIT_SYNC").is_none()
        {
            std::env::set_var("__NV_DISABLE_EXPLICIT_SYNC", "1");
        }
        if std::env::var_os("GTK_THEME").is_none() {
            let variant = if prefers_dark() { "dark" } else { "light" };
            std::env::set_var("GTK_THEME", format!("Adwaita:{variant}"));
        }
    }
}

/// The desktop's light/dark choice, asked the way the AppImage's GTK hook asks it.
#[cfg(target_os = "linux")]
fn prefers_dark() -> bool {
    use std::process::Command;
    let portal = Command::new("dbus-send")
        .args([
            "--session",
            "--dest=org.freedesktop.portal.Desktop",
            "--type=method_call",
            "--print-reply",
            "--reply-timeout=1000",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.Settings.Read",
            "string:org.freedesktop.appearance",
            "string:color-scheme",
        ])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| {
            let text = String::from_utf8_lossy(&o.stdout).into_owned();
            text.lines()
                .last()
                .and_then(|l| l.split_whitespace().last().map(str::to_owned))
        });
    match portal.as_deref() {
        Some("1") => return true,
        Some("2") => return false,
        _ => {}
    }
    Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "color-scheme"])
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("prefer-dark"))
}
