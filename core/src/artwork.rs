//! Checks iPod_Control/Artwork/ArtworkDB the way Folder Sync does.
//!
//! Folder Sync (RepriseOS extensions, folder-sync/covers.c, `layout()`)
//! leaves any ArtworkDB alone whose layout it does not know, and reports
//! "Unsupported artwork index". This is a port of that test, so PodSync can
//! say in advance whether the iPod will show the message.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The four iPod classic thumbnail formats and their sides, as in Folder Sync.
const FORMATS: [u32; 4] = [1055, 1060, 1061, 1068];
const SIDES: [u32; 4] = [128, 320, 56, 128];
const MAX_COVERS: u32 = 4096;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", tag = "state")]
pub enum ArtworkDbState {
    /// No ArtworkDB yet: Folder Sync creates one.
    Missing,
    /// Folder Sync can add covers to it.
    Supported,
    /// Folder Sync stops with "Unsupported artwork index".
    Unsupported { reason: String },
}

pub fn artwork_db_path(root: &Path) -> PathBuf {
    root.join("iPod_Control/Artwork/ArtworkDB")
}

pub fn artwork_db_state(root: &Path) -> ArtworkDbState {
    let path = artwork_db_path(root);
    match std::fs::read(&path) {
        Ok(bytes) => match check_layout(&bytes) {
            Ok(()) => ArtworkDbState::Supported,
            Err(reason) => ArtworkDbState::Unsupported {
                reason: reason.into(),
            },
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => ArtworkDbState::Missing,
        Err(e) => ArtworkDbState::Unsupported {
            reason: format!("Cannot read ArtworkDB: {e}"),
        },
    }
}

fn get(db: &[u8], at: u32) -> Option<u32> {
    let at = at as usize;
    db.get(at..at + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn tag(db: &[u8], at: u32, name: &[u8; 4]) -> bool {
    db.get(at as usize..at as usize + 4) == Some(name)
}

/// Mirrors `layout()` in covers.c; the error says which part differs.
pub fn check_layout(db: &[u8]) -> Result<(), &'static str> {
    let bytes = db.len() as u32;
    if db.len() < 52 || !tag(db, 0, b"mhfd") {
        return Err("The file does not start with an mhfd header.");
    }
    if get(db, 8) != Some(bytes) {
        return Err("The header length does not match the file size.");
    }
    if get(db, 20) != Some(3) {
        return Err("It has a section count other than 3 (photo or other database).");
    }
    let mut next = get(db, 28).ok_or("Truncated header.")?.max(100);
    let mut seen = 0u32;
    let mut formats = 0u32;
    let mut p = get(db, 4).ok_or("Truncated header.")?;
    if p < 52 || p > bytes {
        return Err("Bad header size.");
    }
    while p < bytes {
        if !tag(db, p, b"mhsd") {
            return Err("Unexpected section.");
        }
        let h = get(db, p + 4).ok_or("Truncated section.")?;
        let len = get(db, p + 8).ok_or("Truncated section.")?;
        let kind = get(db, p + 12).ok_or("Truncated section.")?;
        if len > bytes - p || h < 16 || h > len || len - h < 12 || !(1..=3).contains(&kind) {
            return Err("Bad section header.");
        }
        let list = p + h;
        let start = get(db, list + 4).ok_or("Truncated list.")?;
        let count = get(db, list + 8).ok_or("Truncated list.")?;
        if start < 12 || start > len - h || seen & (1 << kind) != 0 {
            return Err("Bad or repeated list.");
        }
        seen |= 1 << kind;
        match kind {
            1 if !tag(db, list, b"mhli") => return Err("Missing image list."),
            2 if count != 0 || !tag(db, list, b"mhla") => {
                return Err("It contains photo albums, which Folder Sync leaves alone.")
            }
            3 if !tag(db, list, b"mhlf") => return Err("Missing file list."),
            _ => {}
        }
        let mut off = h + start;
        for _ in 0..count {
            let row = p + off;
            let row_len = get(db, row + 8).ok_or("Truncated row.")?;
            if len - off < 24 || row_len < 24 || row_len > len - off {
                return Err("Bad row.");
            }
            let id = get(db, row + 16).ok_or("Truncated row.")?;
            if kind == 1 {
                if !tag(db, row, b"mhii") || id >= 0x7fff_ffff {
                    return Err("Bad image entry.");
                }
                if id >= next {
                    next = id + 1;
                }
            } else {
                if !tag(db, row, b"mhif") {
                    return Err("Bad file entry.");
                }
                for (i, (&format, &side)) in FORMATS.iter().zip(SIDES.iter()).enumerate() {
                    if id != format {
                        continue;
                    }
                    let size = get(db, row + 20).ok_or("Truncated row.")?;
                    let mut height = side;
                    if id == 1061 && size == 56 * 55 * 2 {
                        height = 55;
                    }
                    if formats & (1 << i) != 0 || size != side * height * 2 {
                        return Err(
                            "It uses thumbnail sizes other than the four iPod classic sizes.",
                        );
                    }
                    formats |= 1 << i;
                }
            }
            off += row_len;
        }
        if off != len {
            return Err("Section length mismatch.");
        }
        p += len;
    }
    if seen != 14 {
        return Err("A section is missing.");
    }
    if formats != 15 {
        return Err("It lacks one of the four iPod classic thumbnail formats.");
    }
    if next >= 0x7fff_ffff - MAX_COVERS {
        return Err("Image ids are exhausted.");
    }
    Ok(())
}

/// The empty ArtworkDB Folder Sync writes (`blank()` in covers.c), used in tests
/// and as a reference for what a supported file looks like.
pub fn blank_artwork_db() -> Vec<u8> {
    let size = 132 + 3 * (96 + 92) + 4 * 124;
    let mut db = vec![0u8; size];
    let put = |db: &mut [u8], at: usize, v: u32| db[at..at + 4].copy_from_slice(&v.to_le_bytes());
    let node = |db: &mut [u8], at: usize, t: &[u8; 4], len: u32, extent: u32| {
        db[at..at + 4].copy_from_slice(t);
        db[at + 4..at + 8].copy_from_slice(&len.to_le_bytes());
        db[at + 8..at + 12].copy_from_slice(&extent.to_le_bytes());
    };
    node(&mut db, 0, b"mhfd", 132, size as u32);
    put(&mut db, 16, 6);
    put(&mut db, 20, 3);
    put(&mut db, 28, 100);
    put(&mut db, 48, 2);
    let mut s = 132;
    for (i, t) in [b"mhli", b"mhla", b"mhlf"].iter().enumerate() {
        let kind = i as u32 + 1;
        node(
            &mut db,
            s,
            b"mhsd",
            96,
            188 + if kind == 3 { 4 * 124 } else { 0 },
        );
        put(&mut db, s + 12, kind);
        node(&mut db, s + 96, t, 92, if kind == 3 { 4 } else { 0 });
        s += 188;
    }
    for i in 0..4 {
        node(&mut db, s, b"mhif", 124, 124);
        put(&mut db, s + 16, FORMATS[i]);
        put(&mut db, s + 20, SIDES[i] * SIDES[i] * 2);
        s += 124;
    }
    db
}

/// Renames ArtworkDB to ArtworkDB.bak (or .bak.1, .bak.2 … if taken).
/// Nothing is deleted or overwritten.
pub fn rename_artwork_db(root: &Path) -> crate::Result<PathBuf> {
    let current = artwork_db_path(root);
    if !current.is_file() {
        return Err("There is no ArtworkDB to rename.".into());
    }
    let mut target = current.with_file_name("ArtworkDB.bak");
    let mut n = 1;
    while target.exists() {
        target = current.with_file_name(format!("ArtworkDB.bak.{n}"));
        n += 1;
    }
    std::fs::rename(&current, &target).map_err(|e| crate::io_err(current.display(), e))?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_database_is_supported() {
        assert_eq!(check_layout(&blank_artwork_db()), Ok(()));
    }

    #[test]
    fn foreign_layouts_are_unsupported() {
        assert!(check_layout(b"garbage").is_err());
        let mut db = blank_artwork_db();
        db[20] = 4; // a fourth section, as in a photo database
        assert!(check_layout(&db).is_err());
        let mut db = blank_artwork_db();
        // Change the 320x320 format to another size.
        let at = 132 + 3 * 188 + 124 + 20;
        db[at..at + 4].copy_from_slice(&(240u32 * 240 * 2).to_le_bytes());
        assert!(check_layout(&db).is_err());
    }

    #[test]
    fn rename_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let art = dir.path().join("iPod_Control/Artwork");
        std::fs::create_dir_all(&art).unwrap();
        std::fs::write(art.join("ArtworkDB"), b"new").unwrap();
        std::fs::write(art.join("ArtworkDB.bak"), b"old").unwrap();
        let target = rename_artwork_db(dir.path()).unwrap();
        assert_eq!(target.file_name().unwrap(), "ArtworkDB.bak.1");
        assert_eq!(std::fs::read(art.join("ArtworkDB.bak")).unwrap(), b"old");
        assert_eq!(artwork_db_state(dir.path()), ArtworkDbState::Missing);
    }
}
