//! Health checks for the Device screen.

use crate::artwork::{artwork_db_state, ArtworkDbState};
use crate::fixes::{itunes_music, plan_missing_covers, unsafe_covers};
use crate::library::{cover_file_required, IssueKind, Library};
use crate::plan::default_cover;
use crate::playback::FORMAT_EXTENSIONS;
use std::collections::{BTreeMap, BTreeSet};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum CheckStatus {
    Ok,
    Warning,
    Info,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Fix {
    /// What the GUI sends back to run the fix.
    pub action: String,
    pub label: String,
    /// When set, the GUI asks this question before running the fix.
    pub confirm: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    pub id: String,
    pub title: String,
    pub status: CheckStatus,
    pub summary: String,
    pub detail: String,
    pub items: Vec<String>,
    pub fix: Option<Fix>,
}

fn normalize(name: &str) -> String {
    name.to_lowercase().replace(['_', ' '], "-")
}

/// The extension ids with an .rvx file in /Reprise/Extensions.
pub fn installed_extensions(root: &Path) -> BTreeSet<String> {
    std::fs::read_dir(root.join("Reprise/Extensions"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.to_lowercase().ends_with(".rvx") && !n.starts_with("._"))
        .map(|n| normalize(&n[..n.len() - 4]).replace('-', ""))
        .collect()
}

/// One extension the music needs, with how many songs need it.
#[derive(Debug, Clone, PartialEq)]
pub struct Needed {
    pub id: &'static str,
    pub name: &'static str,
    pub songs: usize,
    pub installed: bool,
}

/// What the music in the libraries needs: Folder Sync always, each format extension of a
/// format that occurs, and Codec, the library they share, with any of them.
pub fn needed_extensions(root: &Path, libraries: &[&Library]) -> Vec<Needed> {
    let installed = installed_extensions(root);
    let mut songs: BTreeMap<&str, BTreeSet<&Path>> = BTreeMap::new();
    for library in libraries {
        let tracks = library.albums.iter().flat_map(|a| a.tracks.iter()).chain(library.loose.iter());
        for track in tracks {
            if let Some(id) = track.needs.as_deref() {
                if let Some((id, _)) = FORMAT_EXTENSIONS.iter().find(|(e, _)| *e == id) {
                    // A song on the iPod and in the library counts once, by its file name.
                    songs.entry(id).or_default().insert(Path::new(&track.file_name));
                }
            }
        }
    }
    let total: usize = songs.values().map(BTreeSet::len).sum();
    let mut out = vec![Needed {
        id: "folder-sync",
        name: "Folder Sync",
        songs: 0,
        installed: false,
    }];
    if total > 0 {
        out.push(Needed { id: "codec", name: "Codec", songs: total, installed: false });
    }
    for (id, name) in FORMAT_EXTENSIONS {
        if let Some(set) = songs.get(id) {
            out.push(Needed { id, name, songs: set.len(), installed: false });
        }
    }
    for n in &mut out {
        n.installed = installed.contains(&n.id.replace('-', ""));
    }
    out
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The Device screen's checks. `source` is the music library, when it is scanned: its
/// formats count for the extensions too.
pub fn run_checks(root: &Path, ipod: &Library, source: Option<&Library>) -> Vec<Check> {
    let mut checks = Vec::new();

    let mut libraries = vec![ipod];
    libraries.extend(source);
    let needed = needed_extensions(root, &libraries);
    let missing: Vec<&Needed> = needed.iter().filter(|n| !n.installed).collect();
    let names = |list: &[&Needed]| list.iter().map(|n| n.name).collect::<Vec<_>>().join(", ");
    checks.push(Check {
        id: "extensions".into(),
        title: "RepriseOS extensions".into(),
        status: if missing.is_empty() { CheckStatus::Ok } else { CheckStatus::Warning },
        summary: if missing.is_empty() {
            format!(
                "Everything your music needs is in /Reprise/Extensions: {}.",
                names(&needed.iter().collect::<Vec<_>>())
            )
        } else {
            format!("Missing: {}.", names(&missing))
        },
        detail: "Folder Sync builds the iPod's library from /Music. Opus, Vorbis, WavPack, Hi-Res WAV/AIFF and FLAC each play through their own extension and Codec, the library they share. Without it a song of that format shows in the library but stays at 0:00. Install missing extensions with the RepriseOS Installer under Apps & Extensions; PodSync does not install anything itself.".into(),
        items: needed
            .iter()
            .map(|n| {
                let songs = if n.songs > 0 {
                    format!(" ({} on the iPod or in your music)", count(n.songs, "song", "songs"))
                } else {
                    String::new()
                };
                let state = if n.installed {
                    "installed".to_string()
                } else if n.songs > 0 && n.id != "codec" {
                    "not found: these songs stay at 0:00".to_string()
                } else {
                    "not found".to_string()
                };
                format!("{}: {state}{songs}", n.name)
            })
            .collect(),
        fix: None,
    });

    let loose = &ipod.loose;
    checks.push(Check {
        id: "loose".into(),
        title: "Music outside album folders".into(),
        status: if loose.is_empty() { CheckStatus::Ok } else { CheckStatus::Warning },
        summary: if loose.is_empty() {
            "Every song in /Music is inside an album folder.".into()
        } else {
            format!("{} directly in /Music.", count(loose.len(), "file", "files"))
        },
        detail: "Folder Sync uses one cover per folder, so songs loose in /Music share one cover. Sorting moves each into /Music/<Album>/; nothing is overwritten.".into(),
        items: loose.iter().map(|t| t.file_name.clone()).collect(),
        fix: (!loose.is_empty()).then(|| Fix {
            action: "sort-loose".into(),
            label: "Sort into albums".into(),
            confirm: Some(format!(
                "Move {} into album folders in /Music?",
                count(loose.len(), "file", "files")
            )),
        }),
    });

    let without: Vec<_> = ipod.albums.iter().filter(|a| a.cover_file.is_none()).collect();
    let makeable = plan_missing_covers(ipod);
    checks.push(Check {
        id: "covers".into(),
        title: "Album folders without cover.jpg".into(),
        status: if without.is_empty() { CheckStatus::Ok } else { CheckStatus::Warning },
        summary: if without.is_empty() {
            "Every album folder has a cover.".into()
        } else {
            format!(
                "{} without a cover file; {} can be made from the music.",
                count(without.len(), "folder", "folders"),
                makeable.len()
            )
        },
        detail: "Folder Sync reads the art inside FLAC, MP3, M4A and M4B files only, and that art can be large or progressive and show up broken. Albums of Opus, Vorbis, WavPack, WAV or AIFF files show a cover only from a cover file. PodSync writes a 320x320 baseline cover.jpg from the art in the songs.".into(),
        items: without
            .iter()
            .map(|a| {
                let folder = format!("/Music/{}", a.folder.clone().unwrap_or_default());
                match (cover_file_required(a), default_cover(a)) {
                    (Some(formats), None) => format!("{folder}: no cover for {formats}, and no art in them"),
                    (Some(formats), Some(_)) => format!("{folder}: no cover for {formats}"),
                    (None, None) => format!("{folder}: no art in the songs"),
                    (None, Some(_)) => folder,
                }
            })
            .collect(),
        fix: (!makeable.is_empty()).then(|| Fix {
            action: "make-covers".into(),
            label: "Make covers".into(),
            confirm: None,
        }),
    });

    let bad = unsafe_covers(ipod);
    checks.push(Check {
        id: "cover-format".into(),
        title: "Covers the iPod may show broken".into(),
        status: if bad.is_empty() { CheckStatus::Ok } else { CheckStatus::Warning },
        summary: if bad.is_empty() {
            "All cover files are PNGs or baseline JPEGs of at most 320x320.".into()
        } else {
            format!("{} progressive or larger than 320x320.", count(bad.len(), "cover is", "covers are"))
        },
        detail: "Converting writes a new 320x320 baseline cover.jpg; the original stays next to it as <name>.original.".into(),
        items: bad.iter().map(|(f, p)| format!("/Music/{f}/{}", p.file_name().unwrap_or_default().to_string_lossy())).collect(),
        fix: (!bad.is_empty()).then(|| Fix {
            action: "convert-covers".into(),
            label: "Convert covers".into(),
            confirm: Some(format!("Convert {}? The originals are kept as .original files.", count(bad.len(), "cover", "covers"))),
        }),
    });

    let split: Vec<_> = ipod
        .albums
        .iter()
        .filter(|a| a.issue(&IssueKind::Split).is_some())
        .collect();
    checks.push(Check {
        id: "split".into(),
        title: "Albums the iPod splits in two".into(),
        status: if split.is_empty() { CheckStatus::Ok } else { CheckStatus::Warning },
        summary: if split.is_empty() {
            "In every folder the songs agree on ALBUM, ALBUMARTIST and COMPILATION.".into()
        } else {
            format!("{} with songs that differ in ALBUM, ALBUMARTIST or COMPILATION.", count(split.len(), "folder", "folders"))
        },
        detail: "The iPod groups albums by these tags, so one folder can show up as two albums. Use Merge into one album in the Library to make them equal.".into(),
        items: split.iter().map(|a| format!("/Music/{}", a.folder.clone().unwrap_or_default())).collect(),
        fix: (!split.is_empty()).then(|| Fix {
            action: "open-library-issues".into(),
            label: "Fix in Library".into(),
            confirm: None,
        }),
    });

    let state = artwork_db_state(root);
    let (status, summary) = match &state {
        ArtworkDbState::Missing => (CheckStatus::Ok, "No ArtworkDB yet; Folder Sync makes one.".to_string()),
        ArtworkDbState::Supported => (CheckStatus::Ok, "Folder Sync can add covers to the ArtworkDB.".to_string()),
        ArtworkDbState::Unsupported { reason } => (
            CheckStatus::Warning,
            format!("Folder Sync will report \"Unsupported artwork index\": {reason}"),
        ),
    };
    let unsupported = matches!(state, ArtworkDbState::Unsupported { .. });
    checks.push(Check {
        id: "artworkdb".into(),
        title: "Artwork database".into(),
        status,
        summary,
        detail: "iPod_Control/Artwork/ArtworkDB holds the covers the iPod shows. Folder Sync leaves a database with an unknown layout (for example from iTunes with photos) alone and shows no new covers. Renaming it to ArtworkDB.bak lets Folder Sync start a fresh one.".into(),
        items: Vec::new(),
        fix: unsupported.then(|| Fix {
            action: "rename-artworkdb".into(),
            label: "Rename to ArtworkDB.bak".into(),
            confirm: Some("Rename ArtworkDB to ArtworkDB.bak? Covers of music that iTunes put on the iPod will no longer show; Folder Sync rebuilds covers for the music in /Music. The old file is kept, so you can rename it back.".into()),
        }),
    });

    let itunes = itunes_music(root);
    checks.push(Check {
        id: "itunes".into(),
        title: "Music in iPod_Control/Music".into(),
        status: if itunes.foreign.is_empty() { CheckStatus::Ok } else { CheckStatus::Info },
        summary: if itunes.files == 0 {
            "No music from iTunes on this iPod.".into()
        } else if itunes.foreign.is_empty() {
            format!("{} from iTunes ({}).", count(itunes.files, "file", "files"), crate::plan::human_bytes(itunes.bytes))
        } else {
            format!("{} do not look like iTunes copies.", count(itunes.foreign.len(), "file", "files"))
        },
        detail: "iTunes keeps its music in iPod_Control/Music under names like F12/ABCD.m4a. Files with other names were probably copied by hand; Folder Sync ignores them. PodSync only shows them and changes nothing here.".into(),
        items: itunes.foreign.iter().take(200).cloned().collect(),
        fix: None,
    });

    checks
}
