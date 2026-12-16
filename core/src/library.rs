//! Scanning the music library and the iPod's /Music into albums.

use crate::cache::ScanCache;
use crate::cover;
use crate::media::{is_music, track_problems, TrackInfo, TrackProblem};
use crate::playback;
use crate::sanitize::UNKNOWN_ALBUM;
use crate::trackorder::{self, Order};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum IssueKind {
    TooManyChannels,
    SampleRateTooHigh,
    SampleRateTooLow,
    /// The format extension refuses the file for another reason.
    Unplayable,
    Converted,
    TooLarge,
    NoAlbum,
    /// Tracks differ in ALBUM, album artist or COMPILATION: the iPod shows two albums.
    Split,
    /// Tracks carry different embedded covers and the folder has no cover file.
    MixedCovers,
    NoCover,
    /// cover.jpg is progressive or larger than 320x320.
    CoverNotSafe,
    /// TRACKNUMBER is missing, empty or used twice.
    TrackNumbers,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Severity {
    /// Something the iPod will get wrong.
    Warning,
    /// Worth knowing, nothing breaks.
    Notice,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    pub kind: IssueKind,
    pub severity: Severity,
    pub message: String,
    pub tracks: Vec<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum AlbumStatus {
    #[default]
    New,
    Partial,
    OnIpod,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Album {
    pub id: String,
    pub title: String,
    pub album_tag: Option<String>,
    /// Album artist as shown: ALBUMARTIST, the shared artist, or "Various Artists".
    pub artist: String,
    pub compilation: bool,
    pub tracks: Vec<TrackInfo>,
    pub dirs: Vec<PathBuf>,
    /// On the iPod: the folder under /Music ("" for loose files).
    pub folder: Option<String>,
    pub cover_file: Option<PathBuf>,
    pub size: u64,
    pub formats: Vec<String>,
    pub max_sample_rate: Option<u32>,
    pub max_bit_depth: Option<u8>,
    pub issues: Vec<Issue>,
    pub status: AlbumStatus,
    /// Tracks already on the iPod, for source albums.
    pub on_ipod: usize,
    /// The iPod folder holding most of the matching tracks.
    pub ipod_folder: Option<String>,
    /// What the tags and file names say about the order of the songs.
    #[serde(default)]
    pub order: Order,
}

impl Album {
    pub fn has_warning(&self) -> bool {
        self.issues.iter().any(|i| i.severity == Severity::Warning)
    }

    pub fn issue(&self, kind: &IssueKind) -> Option<&Issue> {
        self.issues.iter().find(|i| &i.kind == kind)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ScanError {
    pub path: PathBuf,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Library {
    /// The folder scanned; for the music library the first of `roots`.
    pub root: PathBuf,
    /// Music library only: every folder that was scanned.
    #[serde(default)]
    pub roots: Vec<PathBuf>,
    /// Music library only: chosen folders that do not exist right now (an unplugged drive).
    #[serde(default)]
    pub missing: Vec<PathBuf>,
    pub albums: Vec<Album>,
    /// iPod only: music files directly in /Music, outside an album folder.
    pub loose: Vec<TrackInfo>,
    pub track_count: usize,
    pub bytes: u64,
    pub errors: Vec<ScanError>,
    /// Files read from the cache instead of from disk.
    pub cached: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgress {
    pub done: usize,
    pub total: usize,
    pub file: String,
}

fn hidden(entry: &walkdir::DirEntry) -> bool {
    entry.depth() > 0
        && entry
            .file_name()
            .to_str()
            .is_some_and(|n| n.starts_with('.'))
}

fn music_files(root: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| !hidden(e))
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file() && is_music(e.path()))
        .map(|e| e.into_path())
        .collect();
    files.sort();
    files
}

fn read_all(
    files: &[PathBuf],
    cache: &mut ScanCache,
    progress: &mut dyn FnMut(ScanProgress),
) -> (Vec<TrackInfo>, Vec<ScanError>) {
    let mut tracks = Vec::with_capacity(files.len());
    let mut errors = Vec::new();
    for (i, path) in files.iter().enumerate() {
        if i % 8 == 0 || i + 1 == files.len() {
            progress(ScanProgress {
                done: i,
                total: files.len(),
                file: path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            });
        }
        match cache.track(path) {
            Ok(track) => tracks.push(track),
            Err(message) => errors.push(ScanError {
                path: path.clone(),
                message,
            }),
        }
    }
    (tracks, errors)
}

pub fn short_hash(text: &str) -> String {
    Sha256::digest(text.as_bytes())[..8]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn norm(s: &str) -> String {
    s.trim().to_lowercase()
}

/// How the iPod tells albums apart: ALBUM, the album artist (ALBUMARTIST, or
/// ARTIST when that is missing and the album is no compilation) and COMPILATION.
pub fn ipod_album_key(track: &TrackInfo) -> (String, String, bool) {
    let artist = match (&track.album_artist, track.compilation) {
        (Some(a), _) => norm(a),
        (None, true) => String::new(),
        (None, false) => norm(track.artist.as_deref().unwrap_or("")),
    };
    (
        norm(track.album.as_deref().unwrap_or("")),
        artist,
        track.compilation,
    )
}

/// Builds an album from tracks that will share one folder.
fn build_album(id: String, mut tracks: Vec<TrackInfo>, ipod_folder: Option<String>) -> Album {
    tracks.sort_by(|a, b| {
        (a.disc.unwrap_or(0), a.track.unwrap_or(0), &a.file_name).cmp(&(
            b.disc.unwrap_or(0),
            b.track.unwrap_or(0),
            &b.file_name,
        ))
    });
    // Missing or duplicated track numbers: the numbers in the file names decide the order.
    let order = trackorder::check(&tracks);
    if let Order::FromNames { numbers } = &order {
        for t in &mut tracks {
            if let Some(n) = numbers.iter().find(|n| n.path == t.path) {
                t.name_track = Some(n.track);
                t.name_disc = n.disc;
            }
        }
        tracks.sort_by_key(|t| {
            (
                t.name_disc.or(t.disc).unwrap_or(0),
                t.name_track.unwrap_or(0),
            )
        });
    }
    let dirs: BTreeSet<PathBuf> = tracks
        .iter()
        .filter_map(|t| t.path.parent().map(Path::to_path_buf))
        .collect();
    let dirs: Vec<PathBuf> = dirs.into_iter().collect();

    let most_common = |values: Vec<Option<String>>| -> Option<String> {
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for v in values.into_iter().flatten() {
            *counts.entry(v).or_default() += 1;
        }
        counts.into_iter().max_by_key(|(_, n)| *n).map(|(v, _)| v)
    };
    let album_tag = most_common(tracks.iter().map(|t| t.album.clone()).collect());
    let album_artists: BTreeSet<_> = tracks
        .iter()
        .filter_map(|t| t.album_artist.clone())
        .collect();
    let artists: BTreeSet<_> = tracks.iter().filter_map(|t| t.artist.clone()).collect();
    let compilation = !tracks.is_empty() && tracks.iter().all(|t| t.compilation);
    let artist = if album_artists.len() == 1 {
        album_artists.iter().next().cloned().unwrap_or_default()
    } else if album_artists.is_empty() && artists.len() == 1 {
        artists.iter().next().cloned().unwrap_or_default()
    } else if let Some(a) = most_common(tracks.iter().map(|t| t.album_artist.clone()).collect())
        .filter(|_| !compilation && album_artists.len() > 1)
    {
        a
    } else {
        "Various Artists".into()
    };

    let cover_file = if ipod_folder.is_some() {
        dirs.first().and_then(|d| cover::ipod_cover_file(d))
    } else {
        dirs.iter().find_map(|d| cover::source_cover_file(d))
    };
    let formats: BTreeSet<String> = tracks.iter().map(|t| t.format.clone()).collect();
    let mut album = Album {
        id,
        title: album_tag
            .clone()
            .unwrap_or_else(|| UNKNOWN_ALBUM.to_string()),
        album_tag,
        artist,
        compilation,
        size: tracks.iter().map(|t| t.size).sum(),
        formats: formats.into_iter().collect(),
        max_sample_rate: tracks.iter().filter_map(|t| t.sample_rate).max(),
        max_bit_depth: tracks.iter().filter_map(|t| t.bit_depth).max(),
        dirs,
        folder: ipod_folder,
        cover_file,
        tracks,
        order,
        ..Default::default()
    };
    album.issues = album_issues(&album);
    album
}

fn problem_kind(p: &TrackProblem) -> IssueKind {
    match p {
        TrackProblem::TooManyChannels => IssueKind::TooManyChannels,
        TrackProblem::SampleRateTooHigh { .. } => IssueKind::SampleRateTooHigh,
        TrackProblem::SampleRateTooLow => IssueKind::SampleRateTooLow,
        TrackProblem::Unplayable { .. } => IssueKind::Unplayable,
        TrackProblem::Converted => IssueKind::Converted,
        TrackProblem::TooLarge => IssueKind::TooLarge,
        TrackProblem::NoAlbum => IssueKind::NoAlbum,
    }
}

/// Every problem of an album, one entry per kind with the tracks it affects.
/// When no track of the album is a FLAC, MP3, M4A or M4B file with art in it, Folder Sync
/// shows a cover only from a cover file in the folder. Returns the formats that need it,
/// such as "Opus and WavPack files".
pub fn cover_file_required(album: &Album) -> Option<String> {
    if album
        .tracks
        .iter()
        .any(|t| playback::embedded_cover_read(&t.path) && !t.pictures.is_empty())
    {
        return None;
    }
    let formats: BTreeSet<&str> = album
        .tracks
        .iter()
        .filter(|t| !playback::embedded_cover_read(&t.path))
        .map(|t| t.format.as_str())
        .collect();
    if formats.is_empty() {
        return None;
    }
    let names: Vec<&str> = formats.into_iter().collect();
    let list = match names.as_slice() {
        [one] => one.to_string(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
        [] => unreachable!(),
    };
    Some(format!("{list} files"))
}

pub fn album_issues(album: &Album) -> Vec<Issue> {
    let mut issues: Vec<Issue> = Vec::new();
    for track in &album.tracks {
        for problem in track_problems(track) {
            let kind = problem_kind(&problem);
            if let Some(issue) = issues.iter_mut().find(|i| i.kind == kind) {
                issue.tracks.push(track.path.clone());
            } else {
                issues.push(Issue {
                    severity: if problem == TrackProblem::Converted {
                        Severity::Notice
                    } else {
                        Severity::Warning
                    },
                    message: problem.message(),
                    kind,
                    tracks: vec![track.path.clone()],
                });
            }
        }
    }

    match &album.order {
        Order::Fine => {}
        Order::FromNames { .. } => issues.push(Issue {
            kind: IssueKind::TrackNumbers,
            severity: Severity::Warning,
            message: "Track numbers are missing or used twice. The file names give a clear order, so PodSync can write the track numbers from them.".into(),
            tracks: album.tracks.iter().map(|t| t.path.clone()).collect(),
        }),
        Order::Unclear { reason } => issues.push(Issue {
            kind: IssueKind::TrackNumbers,
            severity: Severity::Warning,
            message: format!("Track numbers are missing or used twice, and PodSync cannot take them from the file names: {reason}. The iPod may play the songs in the wrong order."),
            tracks: album.tracks.iter().map(|t| t.path.clone()).collect(),
        }),
    }

    let keys: BTreeSet<_> = album.tracks.iter().map(ipod_album_key).collect();
    if keys.len() > 1 {
        issues.push(Issue {
            kind: IssueKind::Split,
            severity: Severity::Warning,
            message: format!(
                "The iPod will show this as {} albums: the tracks differ in ALBUM, ALBUMARTIST or COMPILATION.",
                keys.len()
            ),
            tracks: album.tracks.iter().map(|t| t.path.clone()).collect(),
        });
    }

    if album.cover_file.is_none() {
        let covers: BTreeSet<_> = album
            .tracks
            .iter()
            .filter_map(|t| t.front_picture().map(|p| p.hash.clone()))
            .collect();
        let required = cover_file_required(album);
        if covers.len() > 1 {
            issues.push(Issue {
                kind: IssueKind::MixedCovers,
                severity: Severity::Warning,
                message: format!(
                    "The tracks carry {} different covers. Choose the one to use for the album.",
                    covers.len()
                ),
                tracks: Vec::new(),
            });
        } else if covers.is_empty() {
            issues.push(Issue {
                kind: IssueKind::NoCover,
                severity: if required.is_some() { Severity::Warning } else { Severity::Notice },
                message: match &required {
                    Some(formats) => format!(
                        "No cover found: Folder Sync needs a cover file for {formats} and there is no cover image in the folder or in the tracks. The album shows without a cover."
                    ),
                    None => "No cover: no cover image in the folder and none in the tracks.".into(),
                },
                tracks: Vec::new(),
            });
        } else if let (Some(formats), Some(_)) = (&required, &album.folder) {
            issues.push(Issue {
                kind: IssueKind::NoCover,
                severity: Severity::Warning,
                message: format!(
                    "No cover file: Folder Sync cannot read the art inside {formats}, so the album shows without a cover. PodSync can make cover.jpg from the tracks."
                ),
                tracks: Vec::new(),
            });
        }
    }

    if album.folder.is_some() {
        if let Some(file) = &album.cover_file {
            let safe = std::fs::read(file).is_ok_and(|b| cover::shows_well(&b));
            if !safe {
                issues.push(Issue {
                    kind: IssueKind::CoverNotSafe,
                    severity: Severity::Warning,
                    message: "The cover is a progressive JPEG or larger than 320x320, so the iPod may show it blurred or broken.".into(),
                    tracks: Vec::new(),
                });
            }
        } else if !album.tracks.is_empty() && !issues.iter().any(|i| i.kind == IssueKind::NoCover) {
            issues.push(Issue {
                kind: IssueKind::NoCover,
                severity: Severity::Notice,
                message: "No cover.jpg in this folder. PodSync can make one from the tracks."
                    .into(),
                tracks: Vec::new(),
            });
        }
    }
    issues
}

/// Groups source tracks into albums, one folder each on the iPod.
///
/// Tracks of one folder with the same ALBUM tag stay together even when
/// some lack ALBUMARTIST or COMPILATION: that is the album the iPod would
/// split, and PodSync flags it instead of hiding it. Two different album
/// artists under one title (two "Greatest Hits") stay apart. Folders of one
/// album (CD1, CD2) join when ALBUM and ALBUMARTIST match.
pub fn group_source(tracks: Vec<TrackInfo>) -> Vec<Album> {
    let mut by_dir: BTreeMap<(String, String), Vec<TrackInfo>> = BTreeMap::new();
    for track in tracks {
        let dir = track
            .path
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        by_dir
            .entry((dir, norm(track.album.as_deref().unwrap_or(""))))
            .or_default()
            .push(track);
    }
    // Key: (album, album artist) for tagged albums that may span folders,
    // else (album, folder).
    let mut groups: BTreeMap<(String, String, bool), Vec<TrackInfo>> = BTreeMap::new();
    for ((dir, album), tracks) in by_dir {
        let mut by_artist: BTreeMap<String, Vec<TrackInfo>> = BTreeMap::new();
        let mut untagged = Vec::new();
        for t in tracks {
            match &t.album_artist {
                Some(a) => by_artist.entry(norm(a)).or_default().push(t),
                None => untagged.push(t),
            }
        }
        if by_artist.len() == 1 && untagged.is_empty() && !album.is_empty() {
            let (artist, tracks) = by_artist.into_iter().next().unwrap_or_default();
            groups
                .entry((album, artist, true))
                .or_default()
                .extend(tracks);
        } else if by_artist.len() <= 1 {
            let all = by_artist
                .into_values()
                .flatten()
                .chain(untagged)
                .collect::<Vec<_>>();
            groups.entry((album, dir, false)).or_default().extend(all);
        } else {
            // The tracks without an album artist join the biggest group.
            let biggest = by_artist
                .iter()
                .max_by_key(|(_, v)| v.len())
                .map(|(k, _)| k.clone())
                .unwrap_or_default();
            for (artist, mut tracks) in by_artist {
                if artist == biggest {
                    tracks.append(&mut untagged);
                }
                groups
                    .entry((album.clone(), format!("{dir}\u{1}{artist}"), false))
                    .or_default()
                    .extend(tracks);
            }
        }
    }
    groups
        .into_iter()
        .map(|((album, key, _), tracks)| {
            build_album(
                format!("src-{}", short_hash(&format!("{album}\0{key}"))),
                tracks,
                None,
            )
        })
        .collect()
}

/// Scans the music library into albums.
pub fn scan_source(
    root: &Path,
    cache: &mut ScanCache,
    progress: &mut dyn FnMut(ScanProgress),
) -> Library {
    scan_sources(&[root.to_path_buf()], cache, progress)
}

/// Scans several music folders as one library. A folder inside another chosen folder is not
/// scanned twice; a folder that is not there right now is reported in `missing`.
pub fn scan_sources(
    roots: &[PathBuf],
    cache: &mut ScanCache,
    progress: &mut dyn FnMut(ScanProgress),
) -> Library {
    let roots = crate::discover::without_nested(roots);
    let (present, missing): (Vec<PathBuf>, Vec<PathBuf>) =
        roots.iter().cloned().partition(|r| r.is_dir());
    let mut files: Vec<PathBuf> = present.iter().flat_map(|r| music_files(r)).collect();
    files.sort();
    files.dedup();
    let hits_before = cache.hits;
    let (tracks, errors) = read_all(&files, cache, progress);
    let albums = group_source(tracks);
    let mut library = finish(
        present
            .first()
            .or(roots.first())
            .map(PathBuf::as_path)
            .unwrap_or(Path::new("")),
        albums,
        Vec::new(),
        errors,
        cache.hits - hits_before,
    );
    library.roots = present;
    library.missing = missing;
    library
}

/// Scans /Music on the iPod: every folder is one album, as for Folder Sync.
pub fn scan_ipod(
    root: &Path,
    cache: &mut ScanCache,
    progress: &mut dyn FnMut(ScanProgress),
) -> Library {
    let music = root.join("Music");
    let files = if music.is_dir() {
        music_files(&music)
    } else {
        Vec::new()
    };
    let hits_before = cache.hits;
    let (tracks, errors) = read_all(&files, cache, progress);
    let mut loose = Vec::new();
    let mut folders: BTreeMap<String, Vec<TrackInfo>> = BTreeMap::new();
    for track in tracks {
        let parent = track.path.parent().unwrap_or(&music);
        if parent == music {
            loose.push(track);
            continue;
        }
        let rel = parent
            .strip_prefix(&music)
            .map(crate::paths::slashed)
            .unwrap_or_default();
        folders.entry(rel).or_default().push(track);
    }
    let albums = folders
        .into_iter()
        .map(|(folder, tracks)| {
            build_album(
                format!("ipod-{}", short_hash(&folder)),
                tracks,
                Some(folder),
            )
        })
        .collect();
    finish(root, albums, loose, errors, cache.hits - hits_before)
}

fn finish(
    root: &Path,
    albums: Vec<Album>,
    loose: Vec<TrackInfo>,
    errors: Vec<ScanError>,
    cached: usize,
) -> Library {
    let mut albums = albums;
    albums.sort_by_key(|a| (norm(&a.artist), norm(&a.title)));
    let tracks: Vec<&TrackInfo> = albums
        .iter()
        .flat_map(|a| a.tracks.iter())
        .chain(loose.iter())
        .collect();
    Library {
        root: root.to_path_buf(),
        roots: Vec::new(),
        missing: Vec::new(),
        track_count: tracks.len(),
        bytes: tracks.iter().map(|t| t.size).sum(),
        albums,
        loose,
        errors,
        cached,
    }
}

/// The key that says two files are the same song: title, artist and size.
fn song_key(t: &TrackInfo) -> (String, String, u64) {
    (
        norm(&t.display_title()),
        norm(t.artist.as_deref().unwrap_or("")),
        t.size,
    )
}

fn loose_key(t: &TrackInfo) -> (String, String, String) {
    (
        norm(&t.display_title()),
        norm(t.artist.as_deref().unwrap_or("")),
        t.format.clone(),
    )
}

/// Songs on the iPod, to tell which source tracks are already there.
///
/// A song matches on title + artist + size. Songs whose tags PodSync changed
/// on the iPod only differ in size, so title + artist + format + length
/// (within a second) counts too.
/// (title, artist, format) → (length in ms, folder, file) of each song.
type LooseIndex = HashMap<(String, String, String), Vec<(u64, String, PathBuf)>>;

#[derive(Default)]
pub struct SongIndex {
    exact: HashMap<(String, String, u64), (String, PathBuf)>,
    loose: LooseIndex,
}

impl SongIndex {
    pub fn new(ipod: &Library) -> Self {
        let mut index = Self::default();
        let tracks = ipod
            .albums
            .iter()
            .flat_map(|a| {
                a.tracks
                    .iter()
                    .map(move |t| (t, a.folder.clone().unwrap_or_default()))
            })
            .chain(ipod.loose.iter().map(|t| (t, String::new())));
        for (t, folder) in tracks {
            index
                .exact
                .insert(song_key(t), (folder.clone(), t.path.clone()));
            index.loose.entry(loose_key(t)).or_default().push((
                t.duration_ms,
                folder,
                t.path.clone(),
            ));
        }
        index
    }

    fn lookup(&self, t: &TrackInfo) -> Option<(String, PathBuf)> {
        let near = |key: &(String, String, String)| {
            self.loose.get(key).and_then(|v| {
                v.iter()
                    .find(|(ms, _, _)| ms.abs_diff(t.duration_ms) <= 1000)
                    .map(|(_, f, p)| (f.clone(), p.clone()))
            })
        };
        self.exact
            .get(&song_key(t))
            .cloned()
            .or_else(|| near(&loose_key(t)))
            .or_else(|| {
                // A hi-res WAV or AIFF may be on the iPod as the FLAC copy PodSync made of it.
                if matches!(t.format.as_str(), "WAV" | "AIFF") {
                    let mut key = loose_key(t);
                    key.2 = "FLAC".into();
                    near(&key)
                } else {
                    None
                }
            })
    }

    /// The folder (under /Music on an iPod) holding this song, if indexed.
    pub fn find(&self, t: &TrackInfo) -> Option<String> {
        self.lookup(t).map(|(f, _)| f)
    }

    /// The original of a song on the iPod in the indexed library (the music folder): the same
    /// song, or the WAV or AIFF that the iPod holds as a FLAC copy.
    pub fn find_original(&self, t: &TrackInfo) -> Option<PathBuf> {
        self.find_path(t).or_else(|| {
            if t.format != "FLAC" {
                return None;
            }
            ["WAV", "AIFF"].iter().find_map(|format| {
                let mut key = loose_key(t);
                key.2 = (*format).into();
                self.loose.get(&key).and_then(|v| {
                    v.iter()
                        .find(|(ms, _, _)| ms.abs_diff(t.duration_ms) <= 1000)
                        .map(|(_, _, p)| p.clone())
                })
            })
        })
    }

    /// The file of the same song in the indexed library.
    pub fn find_path(&self, t: &TrackInfo) -> Option<PathBuf> {
        self.lookup(t).map(|(_, p)| p)
    }
}

/// For each track, the file of the same song in `other` (iPod or library).
pub fn match_tracks(tracks: &[&TrackInfo], other: &Library) -> Vec<Option<PathBuf>> {
    let index = SongIndex::new(other);
    tracks.iter().map(|t| index.find_path(t)).collect()
}

impl Library {
    pub fn track(&self, path: &Path) -> Option<&TrackInfo> {
        self.albums
            .iter()
            .flat_map(|a| a.tracks.iter())
            .chain(self.loose.iter())
            .find(|t| t.path == path)
    }
}

/// Marks source albums whose songs are already on the iPod.
pub fn mark_on_ipod(source: &mut [Album], ipod: &Library) {
    let index = SongIndex::new(ipod);
    for album in source.iter_mut() {
        let mut found: BTreeMap<String, usize> = BTreeMap::new();
        let mut count = 0;
        for t in &mut album.tracks {
            t.on_ipod = false;
            if let Some(folder) = index.find(t) {
                t.on_ipod = true;
                count += 1;
                *found.entry(folder).or_default() += 1;
            }
        }
        album.on_ipod = count;
        album.ipod_folder = found.into_iter().max_by_key(|(_, n)| *n).map(|(f, _)| f);
        album.status = if count == 0 {
            AlbumStatus::New
        } else if count == album.tracks.len() {
            AlbumStatus::OnIpod
        } else {
            AlbumStatus::Partial
        };
    }
}
