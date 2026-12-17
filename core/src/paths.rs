//! Where PodSync keeps its files: the XDG base directories on Linux, %APPDATA%\PodSync on Windows.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct AppPaths {
    /// ~/.config/podsync (Windows: %APPDATA%\PodSync): settings.
    pub config: PathBuf,
    /// ~/.local/share/podsync (Windows: %APPDATA%\PodSync): logs and tag backups.
    pub data: PathBuf,
    /// ~/.cache/podsync (Windows: %LOCALAPPDATA%\PodSync): the scan cache.
    pub cache: PathBuf,
}

#[cfg(not(windows))]
fn xdg(var: &str, fallback: &str) -> PathBuf {
    std::env::var_os(var)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home().join(fallback))
}

#[cfg(not(windows))]
pub fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

#[cfg(windows)]
pub fn home() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
}

/// A folder from the Windows known-folder API, such as FOLDERID_Music.
#[cfg(windows)]
pub fn known_folder(id: &windows_sys::core::GUID) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    let mut raw: windows_sys::core::PWSTR = std::ptr::null_mut();
    // SAFETY: `id` is a valid GUID and `raw` a writable pointer; Windows allocates the string,
    // which is freed with CoTaskMemFree below.
    let result = unsafe {
        let hr = windows_sys::Win32::UI::Shell::SHGetKnownFolderPath(
            id,
            0,
            std::ptr::null_mut(),
            &mut raw,
        );
        if hr < 0 || raw.is_null() {
            None
        } else {
            let mut len = 0;
            while *raw.add(len) != 0 {
                len += 1;
            }
            Some(PathBuf::from(std::ffi::OsString::from_wide(
                std::slice::from_raw_parts(raw, len),
            )))
        }
    };
    if !raw.is_null() {
        // SAFETY: `raw` came from SHGetKnownFolderPath.
        unsafe { windows_sys::Win32::System::Com::CoTaskMemFree(raw as *const _) };
    }
    result
}

/// The path in a form that works past 260 characters: on Windows `\\?\` in front of an absolute
/// path (and `\\?\UNC\` for a network share); elsewhere the path as it is.
#[cfg(windows)]
pub fn long(path: &Path) -> PathBuf {
    let text = path.as_os_str().to_string_lossy();
    if text.starts_with(r"\\?\") || !path.is_absolute() {
        return path.to_path_buf();
    }
    let text = text.replace('/', "\\");
    match text.strip_prefix(r"\\") {
        Some(share) => PathBuf::from(format!(r"\\?\UNC\{share}")),
        None => PathBuf::from(format!(r"\\?\{text}")),
    }
}

#[cfg(not(windows))]
pub fn long(path: &Path) -> PathBuf {
    path.to_path_buf()
}

/// A path relative to the iPod or a folder, written with `/` on every system, as the iPod and the
/// GUI show it.
pub fn slashed(path: &Path) -> String {
    let text = path.to_string_lossy();
    if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text.into_owned()
    }
}

impl AppPaths {
    #[cfg(not(windows))]
    pub fn from_env() -> Self {
        Self {
            config: xdg("XDG_CONFIG_HOME", ".config").join("podsync"),
            data: xdg("XDG_DATA_HOME", ".local/share").join("podsync"),
            cache: xdg("XDG_CACHE_HOME", ".cache").join("podsync"),
        }
    }

    /// Settings and logs in %APPDATA%\PodSync, the scan cache in %LOCALAPPDATA%\PodSync.
    #[cfg(windows)]
    pub fn from_env() -> Self {
        let roaming = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home().join("AppData").join("Roaming"));
        let local = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home().join("AppData").join("Local"));
        Self {
            config: roaming.join("PodSync"),
            data: roaming.join("PodSync"),
            cache: local.join("PodSync"),
        }
    }

    /// Everything under one folder, for tests.
    pub fn under(root: &std::path::Path) -> Self {
        Self {
            config: root.join("config"),
            data: root.join("data"),
            cache: root.join("cache"),
        }
    }

    pub fn settings_file(&self) -> PathBuf {
        self.config.join("settings.json")
    }
    pub fn logs_dir(&self) -> PathBuf {
        self.data.join("logs")
    }
    pub fn tag_backups_dir(&self) -> PathBuf {
        self.data.join("tag-backups")
    }
    pub fn cover_state_file(&self) -> PathBuf {
        self.data.join("covers.json")
    }
    pub fn scan_cache_file(&self) -> PathBuf {
        self.cache.join("scan-cache.json")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(windows))]
    #[test]
    fn long_paths_stay_as_they_are_off_windows() {
        assert_eq!(long(Path::new("/a/b")), PathBuf::from("/a/b"));
    }

    #[cfg(windows)]
    #[test]
    fn long_paths_get_the_verbatim_prefix_on_windows() {
        assert_eq!(
            long(Path::new(r"C:\Music\a")),
            PathBuf::from(r"\\?\C:\Music\a")
        );
        assert_eq!(
            long(Path::new(r"\\nas\share\a")),
            PathBuf::from(r"\\?\UNC\nas\share\a")
        );
        assert_eq!(long(Path::new(r"\\?\C:\x")), PathBuf::from(r"\\?\C:\x"));
    }
}
