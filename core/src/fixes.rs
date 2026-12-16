//! Repairs for problems found on the iPod. Each repair has a preview that
//! writes nothing, and none of them overwrites or deletes without the GUI
//! asking first.

use crate::cover;
use crate::library::{Album, Library};
use crate::plan::{default_cover, CoverSource, PlannedCover};
use crate::sanitize::{album_folder, album_folder_with_artist, fit_path};
use crate::sync::{rename_no_replace, write_cover};
use crate::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Move {
    pub from: PathBuf,
    pub to: PathBuf,
    pub rel: String,
}

/// Where each loose file in /Music would go: /Music/<Album>/.
pub fn plan_sort_loose(root: &Path, ipod: &Library) -> Vec<Move> {
    let mut owners: HashMap<String, String> = ipod
        .albums
        .iter()
        .filter_map(|a| Some((a.folder.clone()?.to_lowercase(), a.artist.to_lowercase())))
        .collect();
    let mut moves = Vec::new();
    for track in &ipod.loose {
        let artist = track.effective_album_artist();
        let mut folder = album_folder(track.album.as_deref());
        if owners
            .get(&folder.to_lowercase())
            .is_some_and(|owner| owner != &artist.to_lowercase() && !owner.is_empty())
        {
            folder = album_folder_with_artist(track.album.as_deref(), &artist);
        }
        owners
            .entry(folder.to_lowercase())
            .or_insert(artist.to_lowercase());
        let (folder, name) = fit_path(&folder, &track.file_name);
        let to = root.join("Music").join(&folder).join(&name);
        if to.exists() || moves.iter().any(|m: &Move| m.to == to) {
            continue;
        }
        moves.push(Move {
            from: track.path.clone(),
            rel: format!("/Music/{folder}/{name}"),
            to,
        });
    }
    moves
}

/// Moves files without replacing anything; returns the moves done and errors.
pub fn apply_moves(moves: &[Move]) -> (usize, Vec<String>) {
    let mut done = 0;
    let mut errors = Vec::new();
    for m in moves {
        let result =
            m.to.parent()
                .map(std::fs::create_dir_all)
                .transpose()
                .and_then(|_| rename_no_replace(&m.from, &m.to));
        match result {
            Ok(()) => done += 1,
            Err(e) => errors.push(format!("{}: {e}", m.rel)),
        }
    }
    (done, errors)
}

/// A cover.jpg for every album folder that has none but whose tracks carry art.
pub fn plan_missing_covers(ipod: &Library) -> Vec<PlannedCover> {
    ipod.albums
        .iter()
        .filter(|a| a.cover_file.is_none())
        .filter_map(|a| {
            let source = default_cover(a)?;
            let dir = a.dirs.first()?;
            Some(PlannedCover {
                dest: dir.join("cover.jpg"),
                rel: format!("/Music/{}/cover.jpg", a.folder.clone().unwrap_or_default()),
                description: format!("320x320 baseline JPEG from {}", source.describe()),
                source,
                replaces: false,
            })
        })
        .collect()
}

/// Cover files on the iPod that are progressive, not JPEG or too large.
pub fn unsafe_covers(ipod: &Library) -> Vec<(String, PathBuf)> {
    ipod.albums
        .iter()
        .filter_map(|a| {
            let file = a.cover_file.as_ref()?;
            let safe = std::fs::read(file)
                .ok()
                .is_some_and(|b| cover::shows_well(&b));
            (!safe).then(|| (a.folder.clone().unwrap_or_default(), file.clone()))
        })
        .collect()
}

/// Writes covers that do not exist yet.
pub fn write_covers(covers: &[PlannedCover]) -> (usize, Vec<String>) {
    let mut done = 0;
    let mut errors = Vec::new();
    for c in covers {
        match write_cover(c) {
            Ok(true) => done += 1,
            Ok(false) => {}
            Err(e) => errors.push(format!("{}: {e}", c.rel)),
        }
    }
    (done, errors)
}

/// Converts a cover the iPod may show broken. The original is kept as
/// `<name>.original` (which Folder Sync ignores); the new cover.jpg takes its place.
pub fn convert_cover(file: &Path) -> Result<PathBuf> {
    let data = std::fs::read(file).map_err(|e| crate::io_err(file.display(), e))?;
    let jpeg = cover::to_ipod_jpeg(&data)?;
    let mut keep = file.with_file_name(format!(
        "{}.original",
        file.file_name().unwrap_or_default().to_string_lossy()
    ));
    let mut n = 2;
    while keep.exists() {
        keep = file.with_file_name(format!(
            "{}.original{n}",
            file.file_name().unwrap_or_default().to_string_lossy()
        ));
        n += 1;
    }
    rename_no_replace(file, &keep).map_err(|e| crate::io_err(file.display(), e))?;
    let dest = file.with_file_name("cover.jpg");
    crate::sync::write_new(&dest, &jpeg).map_err(|e| {
        let _ = rename_no_replace(&keep, file);
        crate::io_err(dest.display(), e)
    })?;
    Ok(dest)
}

/// Sets a chosen image as an iPod album's cover.jpg. `replace` must come
/// from a confirmation when the folder already has a cover.jpg.
pub fn set_ipod_cover(album: &Album, source: CoverSource, replace: bool) -> Result<bool> {
    let dir = album.dirs.first().ok_or("The album has no folder.")?;
    let dest = dir.join("cover.jpg");
    write_cover(&PlannedCover {
        rel: format!(
            "/Music/{}/cover.jpg",
            album.folder.clone().unwrap_or_default()
        ),
        description: source.describe(),
        replaces: replace && dest.exists(),
        dest,
        source,
    })
}

/// Deletes an album's music files from the iPod (after confirmation in the
/// GUI), then its cover files and the folder if nothing else is left.
pub fn remove_album(root: &Path, album: &Album) -> Result<usize> {
    let music = root.join("Music");
    let mut removed = 0;
    for track in &album.tracks {
        if !track.path.starts_with(&music) {
            return Err("Refusing to delete a file outside /Music.".into());
        }
        match std::fs::remove_file(&track.path) {
            Ok(()) => removed += 1,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(crate::io_err(track.path.display(), e)),
        }
    }
    for dir in &album.dirs {
        if dir == &music || !dir.starts_with(&music) {
            continue;
        }
        let only_covers = std::fs::read_dir(dir)
            .map(|entries| {
                entries.filter_map(|e| e.ok()).all(|e| {
                    let name = e.file_name().to_string_lossy().to_lowercase();
                    cover::COVER_NAMES
                        .iter()
                        .any(|n| n.eq_ignore_ascii_case(&name))
                        || name.starts_with("._")
                })
            })
            .unwrap_or(false);
        if only_covers {
            for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let _ = std::fs::remove_file(entry.path());
            }
            let _ = std::fs::remove_dir(dir);
        }
    }
    Ok(removed)
}

/// Songs on the iPod that the iPod cannot play (above 96 kHz, more than two channels, a block
/// size the FLAC extension refuses, and so on), whether or not PodSync can convert them.
pub fn unplayable_on_ipod(ipod: &Library) -> Vec<&crate::media::TrackInfo> {
    ipod.albums
        .iter()
        .flat_map(|a| a.tracks.iter())
        .chain(ipod.loose.iter())
        .filter(|t| crate::media::track_problems(t).iter().any(|p| p.skips()))
        .collect()
}

/// A song on the iPod that PodSync can replace by a converted copy.
#[derive(Debug, Clone, PartialEq)]
pub struct IpodConversion {
    /// The file on the iPod that the converted copy replaces.
    pub original: PathBuf,
    /// What is decoded: the file on the iPod, or the original in the music folder.
    pub source: PathBuf,
    pub rel: String,
    pub spec: crate::convert::ConvertSpec,
    /// The converted file: the original's name with .flac.
    pub dest: PathBuf,
}

pub fn plan_convert_on_ipod(
    root: &Path,
    ipod: &Library,
    mode: crate::convert::Mode,
) -> Vec<IpodConversion> {
    unplayable_on_ipod(ipod)
        .into_iter()
        .filter_map(|t| {
            let spec = crate::convert::spec_for(t, mode)?;
            let dest = t.path.with_extension("flac");
            let rel = dest
                .strip_prefix(root)
                .map(|p| format!("/{}", crate::paths::slashed(p)))
                .unwrap_or_default();
            Some(IpodConversion {
                original: t.path.clone(),
                source: t.path.clone(),
                rel,
                spec,
                dest,
            })
        })
        .collect()
}

/// Converts songs on the iPod and replaces each original by its converted copy. The GUI asks
/// first. The copy is written under a temporary name and checked by decoding it again; only
/// then does it take the original's place, and an original is never removed before that.
/// Returns how many were replaced, the errors, and whether the user cancelled.
pub fn convert_on_ipod(
    items: &[IpodConversion],
    cancel: &std::sync::atomic::AtomicBool,
    log: &mut dyn FnMut(String),
    progress: &mut dyn FnMut(usize, usize, f32),
) -> (usize, Vec<String>, bool) {
    use crate::convert::{convert_file, ConvertError};
    let mut done = 0;
    let mut errors = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let part = item.dest.with_file_name(format!(
            "{}{}",
            item.dest.file_name().unwrap_or_default().to_string_lossy(),
            crate::sync::PART_SUFFIX
        ));
        let _ = std::fs::remove_file(&part);
        let same = item.dest == item.original;
        if !same && item.dest.exists() {
            errors.push(format!(
                "{}: a file with this name is already on the iPod; left alone.",
                item.rel
            ));
            continue;
        }
        progress(i + 1, items.len(), 0.0);
        match convert_file(&item.source, &part, &item.spec, cancel, &mut |f| {
            progress(i + 1, items.len(), f)
        }) {
            Ok(_) => {}
            Err(ConvertError::Cancelled) => return (done, errors, true),
            Err(ConvertError::Failed(e)) => {
                log(format!("Could not convert {}: {e}", item.rel));
                errors.push(format!("{}: {e}", item.rel));
                continue;
            }
        }
        let swapped = if same {
            let old = item.original.with_file_name(format!(
                "{}.podsync-old",
                item.original
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
            ));
            rename_no_replace(&item.original, &old).and_then(|_| {
                match rename_no_replace(&part, &item.dest) {
                    Ok(()) => {
                        let _ = std::fs::remove_file(&old);
                        Ok(())
                    }
                    Err(e) => {
                        let _ = rename_no_replace(&old, &item.original);
                        Err(e)
                    }
                }
            })
        } else {
            rename_no_replace(&part, &item.dest).and_then(|_| std::fs::remove_file(&item.original))
        };
        match swapped {
            Ok(()) => {
                done += 1;
                log(format!(
                    "Replaced {} by a converted copy ({}).",
                    item.rel, item.spec.description
                ));
            }
            Err(e) => {
                let _ = std::fs::remove_file(&part);
                errors.push(crate::io_err(&item.rel, e));
            }
        }
    }
    (done, errors, false)
}

/// Deletes single songs from the iPod (after confirmation in the GUI); never outside /Music.
pub fn remove_tracks(root: &Path, paths: &[PathBuf]) -> (usize, Vec<String>) {
    let music = root.join("Music");
    let mut removed = 0;
    let mut errors = Vec::new();
    for path in paths {
        if !path.starts_with(&music) {
            errors.push(format!(
                "{}: refusing to delete a file outside /Music.",
                path.display()
            ));
            continue;
        }
        match std::fs::remove_file(path) {
            Ok(()) => removed += 1,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => errors.push(crate::io_err(path.display(), e)),
        }
    }
    (removed, errors)
}

/// Music in iPod_Control/Music whose names do not look like iTunes' own
/// (F00/ABCD.mp3). PodSync only reports these.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ItunesMusic {
    pub files: usize,
    pub bytes: u64,
    pub foreign: Vec<String>,
}

fn itunes_name(name: &str) -> bool {
    match name.rsplit_once('.') {
        Some((stem, ext)) => {
            stem.len() == 4
                && stem
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
                && !ext.is_empty()
                && ext.len() <= 4
        }
        None => false,
    }
}

fn itunes_folder(name: &str) -> bool {
    name.len() == 3 && name.starts_with('F') && name[1..].chars().all(|c| c.is_ascii_digit())
}

pub fn itunes_music(root: &Path) -> ItunesMusic {
    let base = root.join("iPod_Control/Music");
    let mut report = ItunesMusic::default();
    for entry in walkdir::WalkDir::new(&base)
        .min_depth(1)
        .into_iter()
        .flatten()
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy();
        if name.starts_with("._") || name.starts_with('.') {
            continue;
        }
        report.files += 1;
        report.bytes += entry.metadata().map(|m| m.len()).unwrap_or(0);
        let parent_ok = entry.depth() == 2
            && entry
                .path()
                .parent()
                .and_then(|p| p.file_name())
                .is_some_and(|p| itunes_folder(&p.to_string_lossy()));
        if !parent_ok || !itunes_name(&name) {
            let rel = entry
                .path()
                .strip_prefix(root)
                .map(|p| format!("/{}", crate::paths::slashed(p)))
                .unwrap_or_default();
            report.foreign.push(rel);
        }
    }
    report.foreign.sort();
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn itunes_names() {
        assert!(itunes_name("ABCD.mp3"));
        assert!(itunes_name("X1Y2.m4a"));
        assert!(!itunes_name("01 Song.mp3"));
        assert!(itunes_folder("F07"));
        assert!(!itunes_folder("Music"));
    }

    #[test]
    fn reports_foreign_files_in_ipod_control() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("iPod_Control/Music/F01");
        std::fs::create_dir_all(&f).unwrap();
        std::fs::write(f.join("ABCD.mp3"), b"x").unwrap();
        std::fs::write(f.join("My Song.flac"), b"x").unwrap();
        let r = itunes_music(dir.path());
        assert_eq!(r.files, 2);
        assert_eq!(
            r.foreign,
            vec!["/iPod_Control/Music/F01/My Song.flac".to_string()]
        );
    }
}
