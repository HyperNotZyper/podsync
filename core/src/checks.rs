//! Health checks for the Device screen.

use crate::artwork::{artwork_db_state, ArtworkDbState};
use crate::fixes::{itunes_music, plan_missing_covers, unsafe_covers};
use crate::library::{cover_file_required, IssueKind, Library};
use crate::plan::default_cover;
use crate::playback::FORMAT_EXTENSIONS;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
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
    /// Other fixes of the same check, for example "Remove from iPod" next to "Convert".
    #[serde(default)]
    pub more_fixes: Vec<Fix>,
}

/// The extension ids with an .rvx file in /Reprise/Extensions (lower case, no dashes), less any
/// that `PODSYNC_SIMULATE_MISSING_EXTENSIONS` pretends are missing.
pub fn installed_extensions(root: &Path) -> BTreeSet<String> {
    crate::extensions::installed(root)
}

/// One extension the music needs, with how many songs need it and where they are.
#[derive(Debug, Clone, PartialEq)]
pub struct Needed {
    pub id: &'static str,
    pub name: &'static str,
    /// Songs on the selected iPod (and only that iPod) that need it.
    pub on_ipod: usize,
    /// Songs in the scanned music folder on this computer that need it.
    pub in_music: usize,
    pub installed: bool,
}

/// Songs per format extension in one library.
fn songs_by_format(library: Option<&Library>) -> BTreeMap<&'static str, usize> {
    let mut counts = BTreeMap::new();
    let Some(library) = library else {
        return counts;
    };
    let tracks = library
        .albums
        .iter()
        .flat_map(|a| a.tracks.iter())
        .chain(library.loose.iter());
    for track in tracks {
        if let Some(id) = track.needs.as_deref() {
            if let Some((id, _)) = FORMAT_EXTENSIONS.iter().find(|(e, _)| *e == id) {
                *counts.entry(*id).or_insert(0) += 1;
            }
        }
    }
    counts
}

/// What the music needs: Folder Sync always, each format extension of a format that occurs, and
/// Codec, the library they share, with any of them. `ipod` must be the library of the iPod at
/// `root`; the two counts are kept apart and never added up.
pub fn needed_extensions(
    root: &Path,
    ipod: Option<&Library>,
    source: Option<&Library>,
) -> Vec<Needed> {
    let installed = installed_extensions(root);
    let on_ipod = songs_by_format(ipod);
    let in_music = songs_by_format(source);
    let total_ipod: usize = on_ipod.values().sum();
    let total_music: usize = in_music.values().sum();
    let mut out = vec![Needed {
        id: "folder-sync",
        name: "Folder Sync",
        on_ipod: 0,
        in_music: 0,
        installed: false,
    }];
    let format_installed = FORMAT_EXTENSIONS
        .iter()
        .any(|(id, _)| crate::extensions::has(&installed, id));
    if total_ipod + total_music > 0 || format_installed {
        out.push(Needed {
            id: "codec",
            name: "Codec",
            on_ipod: total_ipod,
            in_music: total_music,
            installed: false,
        });
    }
    for (id, name) in FORMAT_EXTENSIONS {
        let (i, m) = (
            on_ipod.get(id).copied().unwrap_or(0),
            in_music.get(id).copied().unwrap_or(0),
        );
        if i + m > 0 {
            out.push(Needed {
                id,
                name,
                on_ipod: i,
                in_music: m,
                installed: false,
            });
        }
    }
    for n in &mut out {
        n.installed = crate::extensions::has(&installed, n.id);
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

    let needed = needed_extensions(root, Some(ipod), source);
    let missing: Vec<&Needed> = needed.iter().filter(|n| !n.installed).collect();
    // A missing extension is a real warning when songs on this iPod need it (they stay at 0:00);
    // when only songs in the music folder need it, it would be a problem once they are synced.
    let on_ipod_missing = missing.iter().any(|n| n.on_ipod > 0);
    let only_music_missing =
        !missing.is_empty() && !on_ipod_missing && missing.iter().any(|n| n.in_music > 0);
    let names = |list: &[&Needed]| list.iter().map(|n| n.name).collect::<Vec<_>>().join(", ");
    checks.push(Check {
        id: "extensions".into(),
        title: "RepriseOS extensions".into(),
        status: if missing.is_empty() {
            CheckStatus::Ok
        } else if only_music_missing {
            CheckStatus::Info
        } else {
            CheckStatus::Warning
        },
        summary: if missing.is_empty() {
            format!(
                "Everything your music needs is in /Reprise/Extensions: {}.",
                names(&needed.iter().collect::<Vec<_>>())
            )
        } else {
            let list = missing
                .iter()
                .map(|n| match (n.on_ipod, n.in_music) {
                    (0, 0) => n.name.to_string(),
                    (i, 0) => format!("{} ({} on this iPod)", n.name, count(i, "song", "songs")),
                    (0, m) => format!("{} ({} in your music folder)", n.name, count(m, "song", "songs")),
                    (i, m) => format!(
                        "{} ({} on this iPod, {} in your music folder)",
                        n.name,
                        count(i, "song", "songs"),
                        count(m, "song", "songs")
                    ),
                })
                .collect::<Vec<_>>()
                .join(", ");
            let have = installed_extensions(root);
            let codec_alone = missing.iter().any(|n| n.id == "codec")
                && FORMAT_EXTENSIONS.iter().any(|(id, _)| crate::extensions::has(&have, id));
            format!(
                "Missing: {list}.{}",
                if codec_alone {
                    " Codec is missing although a format extension is installed: those formats cannot play without it."
                } else if only_music_missing {
                    " No song on this iPod needs it yet; it would be a problem if you sync those songs."
                } else {
                    ""
                }
            )
        },
        detail: "Folder Sync builds the iPod's library from /Music. Opus, Vorbis, WavPack, Hi-Res WAV/AIFF and FLAC each play through their own extension and Codec, the library they share. Without it a song of that format shows in the library but stays at 0:00. Get missing extensions from repriseos.com and install them with the RepriseOS Installer under Apps & Extensions; PodSync does not install anything itself.".into(),
        items: needed
            .iter()
            .map(|n| {
                let mut where_ = Vec::new();
                if n.on_ipod > 0 {
                    where_.push(format!("{} on this iPod", count(n.on_ipod, "song", "songs")));
                }
                if n.in_music > 0 {
                    where_.push(format!("{} in your music folder", count(n.in_music, "song", "songs")));
                }
                let songs = if where_.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", where_.join(", "))
                };
                let state = if n.installed {
                    "installed".to_string()
                } else if n.on_ipod > 0 && n.id != "codec" {
                    "not found: the songs on this iPod stay at 0:00".to_string()
                } else if n.in_music > 0 && n.id != "codec" {
                    "not found: would be a problem if you sync those songs".to_string()
                } else {
                    "not found".to_string()
                };
                format!("{}: {state}{songs}", n.name)
            })
            .collect(),
        fix: None,
        more_fixes: Vec::new(),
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
        more_fixes: Vec::new(),
    });

    let without: Vec<_> = ipod
        .albums
        .iter()
        .filter(|a| a.cover_file.is_none())
        .collect();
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
        more_fixes: Vec::new(),
    });

    let bad = unsafe_covers(ipod);
    checks.push(Check {
        id: "cover-format".into(),
        title: "Covers the iPod may show broken".into(),
        status: if bad.is_empty() { CheckStatus::Ok } else { CheckStatus::Warning },
        summary: if bad.is_empty() {
            "All cover files meet the known requirements (320x320, baseline, 4:2:0). The iPod may still reject one: see Cover Check.".into()
        } else {
            format!("{} break the known requirements.", count(bad.len(), "cover", "covers"))
        },
        detail: "A cover is fine only when it is exactly 320x320, baseline, 4:2:0, 8-bit, without restart markers or extra metadata. Passing does not prove that the iPod accepts it; Cover Check also reads the Folder Sync log. Fixing writes a new cover.jpg from the picture in your music folder; the old file goes into Undo.".into(),
        items: bad
            .iter()
            .map(|(f, p, why)| format!("/Music/{f}/{}: {}", p.file_name().unwrap_or_default().to_string_lossy(), why.join(", ")))
            .collect(),
        fix: Some(Fix {
            action: "open-cover-check".into(),
            label: "Open Cover Check".into(),
            confirm: None,
        }),
        more_fixes: Vec::new(),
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
        more_fixes: Vec::new(),
    });

    let unplayable = crate::fixes::unplayable_on_ipod(ipod);
    let convertible = unplayable
        .iter()
        .filter(|t| crate::convert::is_fixable(t))
        .count();
    checks.push(Check {
        id: "unplayable".into(),
        title: "Songs the iPod cannot play".into(),
        status: if unplayable.is_empty() { CheckStatus::Ok } else { CheckStatus::Warning },
        summary: if unplayable.is_empty() {
            "Every song on the iPod is within what its format extension plays.".into()
        } else {
            format!(
                "{} on the iPod will not play ({convertible} can be converted).",
                count(unplayable.len(), "song", "songs")
            )
        },
        detail: "FLAC, WavPack and WAV/AIFF above 96 kHz, and files with more than two channels, are skipped by the iPod. Convert replaces each song by a FLAC copy the iPod can play (the sample rate comes down to 96 or 88.2 kHz, more than two channels become stereo; tags and cover stay), after you confirm. The converted copy is checked before the original goes. Remove deletes the song from the iPod; your music folder is not touched.".into(),
        items: unplayable
            .iter()
            .map(|t| {
                let why = crate::media::track_problems(t)
                    .iter()
                    .find(|p| p.skips())
                    .map(|p| p.message())
                    .unwrap_or_default();
                let rel = t
                    .path
                    .strip_prefix(root)
                    .map(|p| format!("/{}", crate::paths::slashed(p)))
                    .unwrap_or_else(|_| t.file_name.clone());
                format!("{rel} ({}): {why}", crate::media::quality_label(t))
            })
            .collect(),
        fix: (convertible > 0).then(|| Fix {
            action: "convert-unplayable".into(),
            label: "Convert".into(),
            confirm: Some(format!(
                "Replace {} on the iPod by converted FLAC copies that the iPod can play? The files on the iPod are replaced; your music folder is not touched. PodSync checks each copy before the original is removed.",
                count(convertible, "song", "songs")
            )),
        }),
        more_fixes: (!unplayable.is_empty())
            .then(|| Fix {
                action: "remove-unplayable".into(),
                label: "Remove from iPod".into(),
                confirm: Some(format!(
                    "Delete {} from the iPod? This cannot be undone. Your music folder is not touched.",
                    count(unplayable.len(), "song", "songs")
                )),
            })
            .into_iter()
            .collect(),
    });

    let numbering: Vec<_> = ipod
        .albums
        .iter()
        .filter(|a| a.issue(&IssueKind::TrackNumbers).is_some())
        .collect();
    let fixable_numbering = numbering
        .iter()
        .filter(|a| matches!(a.order, crate::trackorder::Order::FromNames { .. }))
        .count();
    checks.push(Check {
        id: "track-numbers".into(),
        title: "Track numbers missing".into(),
        status: if numbering.is_empty() { CheckStatus::Ok } else { CheckStatus::Warning },
        summary: if numbering.is_empty() {
            "Every album has its own track number on each song.".into()
        } else {
            format!(
                "{} with missing or duplicate track numbers ({fixable_numbering} can be fixed from the file names).",
                count(numbering.len(), "album", "albums")
            )
        },
        detail: "Folder Sync and the iPod play an album in TRACKNUMBER order. When it is missing or used twice, PodSync can read the order from the file names (001_Song, 01 - Song, 1-03 Song, CD2 05 Song) and write TRACKNUMBER and DISCNUMBER. Every change is backed up first and can be undone in the Library.".into(),
        items: numbering
            .iter()
            .map(|a| {
                let how = match &a.order {
                    crate::trackorder::Order::FromNames { .. } => "order from the file names".to_string(),
                    crate::trackorder::Order::Unclear { reason } => format!("cannot be fixed: {reason}"),
                    crate::trackorder::Order::Fine => String::new(),
                };
                format!("/Music/{}: {how}", a.folder.clone().unwrap_or_default())
            })
            .collect(),
        fix: (fixable_numbering > 0).then(|| Fix {
            action: "fix-track-order".into(),
            label: "Fix track order".into(),
            confirm: Some(format!(
                "Write track numbers from the file names for {}? PodSync backs up the old tags first; you can undo it in the Library.",
                count(fixable_numbering, "album", "albums")
            )),
        }),
        more_fixes: Vec::new(),
    });

    let state = artwork_db_state(root);
    let (status, summary) = match &state {
        ArtworkDbState::Missing => (
            CheckStatus::Ok,
            "No ArtworkDB yet; Folder Sync makes one.".to_string(),
        ),
        ArtworkDbState::Supported => (
            CheckStatus::Ok,
            "Folder Sync can add covers to the ArtworkDB.".to_string(),
        ),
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
        more_fixes: Vec::new(),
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
        more_fixes: Vec::new(),
    });

    checks
}
