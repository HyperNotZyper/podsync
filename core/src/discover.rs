//! Finding music folders on the first start. Only a short list of well-known places is looked
//! at (never the whole disk), and each is counted with a small limit on depth, entries and time.

use crate::media::is_music;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use walkdir::WalkDir;

/// A folder with music in it, offered to the user.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub path: PathBuf,
    /// Where the suggestion comes from, such as "Music folder" or "streamrip downloads".
    pub label: String,
    pub files: usize,
    pub bytes: u64,
    /// The count stopped at a limit, so the real numbers are higher.
    pub truncated: bool,
}

const MAX_DEPTH: usize = 8;
const MAX_ENTRIES: usize = 50_000;
const MAX_TIME: Duration = Duration::from_millis(1500);

/// Folder names of music programs and downloaders, looked for inside the Music and Downloads
/// folders and in the home folder. A name that does not exist is simply skipped.
const PROGRAM_FOLDERS: &[(&str, &str)] = &[
    ("Tidal", "Tidal"),
    ("TIDAL", "Tidal"),
    ("tidal-dl-ng", "tidal-dl-ng"),
    ("tidal_dl_ng", "tidal-dl-ng"),
    ("download", "tidal-dl-ng"),
    ("StreamripDownloads", "streamrip"),
    ("streamrip", "streamrip"),
    ("Qobuz", "Qobuz"),
    ("Soulseek", "Soulseek"),
    ("Soulseek Downloads", "Soulseek"),
    ("slskd", "Soulseek"),
    ("Nicotine+", "Nicotine+"),
    ("Nicotine", "Nicotine+"),
    ("nicotine", "Nicotine+"),
];

/// Value of a `KEY="$HOME/Dir"` line of ~/.config/user-dirs.dirs.
pub fn parse_user_dir(text: &str, key: &str, home: &Path) -> Option<PathBuf> {
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| l.strip_prefix(key).is_some_and(|r| r.starts_with('=')))?;
    let value = line.split_once('=')?.1.trim().trim_matches('"');
    let path = match value.strip_prefix("$HOME") {
        Some(rest) => PathBuf::from(format!("{}{rest}", home.display())),
        None => PathBuf::from(value),
    };
    path.is_absolute().then_some(path)
}

#[cfg(not(windows))]
fn system_dir(key: &str, fallback: &str) -> Option<PathBuf> {
    let home = crate::paths::home();
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(".config"));
    std::fs::read_to_string(config.join("user-dirs.dirs"))
        .ok()
        .and_then(|text| parse_user_dir(&text, key, &home))
        .or_else(|| Some(home.join(fallback)))
}

#[cfg(windows)]
fn system_dir(key: &str, _fallback: &str) -> Option<PathBuf> {
    use windows_sys::Win32::UI::Shell::{FOLDERID_Downloads, FOLDERID_Music};
    let id = if key == "XDG_MUSIC_DIR" {
        &FOLDERID_Music
    } else {
        &FOLDERID_Downloads
    };
    crate::paths::known_folder(id)
}

/// The system's folder for music: XDG_MUSIC_DIR on Linux, the Music known folder on Windows.
pub fn music_dir() -> Option<PathBuf> {
    system_dir("XDG_MUSIC_DIR", "Music")
}

fn downloads_dir() -> Option<PathBuf> {
    system_dir("XDG_DOWNLOAD_DIR", "Downloads")
}

/// Every place worth looking at, with a label, in the order they are shown.
pub fn candidate_paths() -> Vec<(PathBuf, String)> {
    let home = crate::paths::home();
    let mut list: Vec<(PathBuf, String)> = Vec::new();
    let music = music_dir();
    let downloads = downloads_dir();
    if let Some(m) = &music {
        list.push((m.clone(), "Music folder".into()));
    }
    let english = home.join("Music");
    if music.as_ref() != Some(&english) {
        list.push((english, "Music folder".into()));
    }
    let parents: Vec<PathBuf> = music
        .iter()
        .chain(downloads.iter())
        .cloned()
        .chain([home.clone()])
        .collect();
    for parent in &parents {
        for (name, label) in PROGRAM_FOLDERS {
            // A bare "download" in the home folder is too generic to look into elsewhere.
            if *name == "download" && parent != &home {
                continue;
            }
            list.push((parent.join(name), format!("{label} downloads")));
        }
    }
    #[cfg(not(windows))]
    for name in ["nicotine/downloads", "Nicotine/downloads"] {
        list.push((
            crate::paths::home().join(".local/share").join(name),
            "Nicotine+ downloads".into(),
        ));
    }
    if let Some(d) = downloads {
        list.push((d, "Downloads".into()));
    }
    list
}

/// Counts music files below `path`, stopping at the limits.
pub fn count_music(path: &Path) -> (usize, u64, bool) {
    let started = Instant::now();
    let (mut files, mut bytes, mut seen) = (0usize, 0u64, 0usize);
    let walker = WalkDir::new(path)
        .max_depth(MAX_DEPTH)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || !e.file_name().to_string_lossy().starts_with('.'));
    for entry in walker.filter_map(|e| e.ok()) {
        seen += 1;
        if seen > MAX_ENTRIES || started.elapsed() > MAX_TIME {
            return (files, bytes, true);
        }
        if entry.file_type().is_file() && is_music(entry.path()) {
            files += 1;
            bytes += entry.metadata().map(|m| m.len()).unwrap_or(0);
        }
    }
    (files, bytes, false)
}

/// The folders that exist and hold music. A folder inside another listed folder is kept: the
/// user may want only that one.
pub fn find_music_folders() -> Vec<Candidate> {
    let mut seen: Vec<PathBuf> = Vec::new();
    let mut found = Vec::new();
    for (path, label) in candidate_paths() {
        if !path.is_dir() {
            continue;
        }
        let key = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        let (files, bytes, truncated) = count_music(&path);
        if files > 0 {
            found.push(Candidate {
                path,
                label,
                files,
                bytes,
                truncated,
            });
        }
    }
    found
}

/// Drops folders that lie inside another folder of the list, so nothing is scanned twice.
pub fn without_nested(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for root in roots {
        if roots
            .iter()
            .any(|other| other != root && root.starts_with(other))
        {
            continue;
        }
        if !out.contains(root) {
            out.push(root.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // user-dirs.dirs only exists on Linux, and these are Unix paths.
    #[cfg(unix)]
    #[test]
    fn reads_the_music_folder_from_user_dirs() {
        let text = "# comment\nXDG_DESKTOP_DIR=\"$HOME/Desktop\"\nXDG_MUSIC_DIR=\"$HOME/Music\"\n";
        let home = Path::new("/home/user");
        assert_eq!(
            parse_user_dir(text, "XDG_MUSIC_DIR", home),
            Some(PathBuf::from("/home/user/Music"))
        );
        assert_eq!(parse_user_dir(text, "XDG_DOWNLOAD_DIR", home), None);
        assert_eq!(
            parse_user_dir("XDG_MUSIC_DIR=\"/data/Music\"", "XDG_MUSIC_DIR", home),
            Some(PathBuf::from("/data/Music"))
        );
        assert_eq!(
            parse_user_dir("XDG_MUSIC_DIR=\"Music\"", "XDG_MUSIC_DIR", home),
            None
        );
    }

    #[test]
    fn nested_folders_are_dropped() {
        let roots = vec![
            PathBuf::from("/m/Tidal"),
            PathBuf::from("/m"),
            PathBuf::from("/x"),
        ];
        assert_eq!(
            without_nested(&roots),
            vec![PathBuf::from("/m"), PathBuf::from("/x")]
        );
    }

    #[test]
    fn counts_music_files_and_skips_hidden_folders() {
        let dir = tempfile::tempdir().unwrap();
        let album = dir.path().join("Artist/Album");
        std::fs::create_dir_all(&album).unwrap();
        std::fs::write(album.join("01.flac"), vec![0u8; 100]).unwrap();
        std::fs::write(album.join("02.OPUS"), vec![0u8; 50]).unwrap();
        std::fs::write(album.join("cover.jpg"), b"x").unwrap();
        std::fs::create_dir_all(dir.path().join(".hidden")).unwrap();
        std::fs::write(dir.path().join(".hidden/03.mp3"), b"x").unwrap();
        assert_eq!(count_music(dir.path()), (2, 150, false));
    }
}
