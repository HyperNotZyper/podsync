//! FAT32-safe names for folders and files under `/Music` on the iPod.

/// Folder Sync skips any file whose path from the iPod root is 255 bytes or longer.
pub const MAX_PATH_BYTES: usize = 254;

/// Name for an album folder when the ALBUM tag is missing.
pub const UNKNOWN_ALBUM: &str = "Unknown Album";

const FORBIDDEN: &[char] = &['/', '\\', ':', '*', '?', '"', '<', '>', '|'];

/// Makes one path component safe for FAT32: forbidden characters and control
/// characters become `_`, no leading dot, no trailing dot or space.
pub fn component(name: &str) -> String {
    let mut out: String = name
        .chars()
        .map(|c| {
            if FORBIDDEN.contains(&c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    out = out.trim_start_matches('.').to_string();
    while out.ends_with('.') || out.ends_with(' ') {
        out.pop();
    }
    // Leading spaces are legal but confusing in file managers.
    out = out.trim_start().to_string();
    // Windows cannot open "CON", "NUL" or "COM1" (with any extension), and the iPod is read
    // by Windows too when it is plugged into a Windows PC.
    let stem = out
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    if RESERVED.contains(&stem.as_str())
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit()
            && stem.as_bytes()[3] != b'0')
    {
        out.insert(0, '_');
    }
    out
}

const RESERVED: &[&str] = &["CON", "PRN", "AUX", "NUL"];

/// Folder name for an album: the ALBUM tag, or "Unknown Album".
pub fn album_folder(album: Option<&str>) -> String {
    let name = component(album.unwrap_or(""));
    if name.is_empty() {
        UNKNOWN_ALBUM.to_string()
    } else {
        name
    }
}

/// Folder name used when two albums share a title but not an album artist.
pub fn album_folder_with_artist(album: Option<&str>, album_artist: &str) -> String {
    let artist = component(album_artist);
    if artist.is_empty() {
        return album_folder(album);
    }
    album_folder(Some(&format!("{} ({artist})", album_folder(album))))
}

/// Cuts a string to at most `max` bytes on a character boundary and tidies the end.
pub fn truncate_bytes(name: &str, max: usize) -> String {
    if name.len() <= max {
        return name.to_string();
    }
    let mut end = max;
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    component(&name[..end])
}

/// Builds `Music/<folder>/<file>` so the path from the iPod root (with its
/// leading slash) stays under 255 bytes. The file name shrinks first, keeping
/// its extension; the folder only shrinks when the file name cannot.
pub fn fit_path(folder: &str, file: &str) -> (String, String) {
    let folder = component(folder);
    let file = component(file);
    let (stem, ext) = match file.rfind('.') {
        Some(i) if i > 0 => (&file[..i], &file[i..]),
        _ => (file.as_str(), ""),
    };
    // "/Music/" + folder + "/" + file
    let fixed = "/Music/".len() + 1;
    let mut folder_out = folder.clone();
    if fixed + folder_out.len() + file.len() <= MAX_PATH_BYTES {
        return (folder_out, file);
    }
    let min_stem = 24.min(stem.len());
    let room_for_folder = MAX_PATH_BYTES.saturating_sub(fixed + min_stem + ext.len());
    if folder_out.len() > room_for_folder {
        folder_out = truncate_bytes(&folder_out, room_for_folder);
    }
    let room_for_stem = MAX_PATH_BYTES.saturating_sub(fixed + folder_out.len() + ext.len());
    let stem_out = truncate_bytes(stem, room_for_stem);
    (folder_out, format!("{stem_out}{ext}"))
}

/// Length in bytes of `/Music/<folder>/<file>` as Folder Sync measures it.
pub fn ipod_path_len(folder: &str, file: &str) -> usize {
    "/Music/".len() + folder.len() + 1 + file.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_forbidden_characters() {
        assert_eq!(
            component(r#"AC/DC: Back\In*Black?"<>|"#),
            "AC_DC_ Back_In_Black_____"
        );
    }

    #[test]
    fn strips_dots_and_spaces_at_the_edges() {
        assert_eq!(component("...hidden"), "hidden");
        assert_eq!(component("Vol. 2. "), "Vol. 2");
        assert_eq!(component("Name. . ."), "Name");
        assert_eq!(component("  padded"), "padded");
    }

    #[test]
    fn unknown_album_when_tag_missing_or_empty() {
        assert_eq!(album_folder(None), "Unknown Album");
        assert_eq!(album_folder(Some("")), "Unknown Album");
        assert_eq!(album_folder(Some("...")), "Unknown Album");
        assert_eq!(album_folder(Some("High Times")), "High Times");
    }

    #[test]
    fn album_artist_suffix() {
        assert_eq!(
            album_folder_with_artist(Some("Greatest Hits"), "Queen"),
            "Greatest Hits (Queen)"
        );
        assert_eq!(album_folder_with_artist(Some("X"), "A/B"), "X (A_B)");
    }

    #[test]
    fn long_paths_fit_under_255_bytes() {
        let folder = "Ä".repeat(200);
        let file = format!("{}.flac", "é".repeat(200));
        let (f, n) = fit_path(&folder, &file);
        assert!(
            ipod_path_len(&f, &n) <= MAX_PATH_BYTES,
            "{}",
            ipod_path_len(&f, &n)
        );
        assert!(n.ends_with(".flac"));
        assert!(f.starts_with('Ä'));
        // Short names pass unchanged.
        assert_eq!(
            fit_path("Album", "01 Song.flac"),
            ("Album".into(), "01 Song.flac".into())
        );
    }

    #[test]
    fn truncation_respects_utf8_boundaries() {
        let s = truncate_bytes("ééé", 3);
        assert_eq!(s, "é");
    }

    #[test]
    fn windows_device_names_get_an_underscore() {
        assert_eq!(component("CON"), "_CON");
        assert_eq!(component("nul.flac"), "_nul.flac");
        assert_eq!(component("COM1"), "_COM1");
        assert_eq!(component("Console"), "Console");
        assert_eq!(component("COM0"), "COM0");
    }
}
