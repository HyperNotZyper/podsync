//! The RepriseOS extensions PodSync knows about: one table with the id, the name, the file in
//! /Reprise/Extensions and which files each one is needed for. PodSync only looks at what is
//! installed; it never installs anything.
//!
//! File names: `folder-sync.rvx`, `codec.rvx`, `flac.rvx`, `opus.rvx`, `vorbis.rvx`,
//! `wavpack.rvx` and `hires-wav.rvx` are the names this project has used from the start. The
//! RepriseOS extensions repository confirms the ids (its folders are named `folder-sync`,
//! `codec`, `flac`, `opus`, `vorbis`, `wavpack`, `hires-wav`) but lists no `.rvx` file names,
//! so the file names are not independently confirmed. Detection ignores case, `-` and `_`.
//!
//! Testing aid: `PODSYNC_SIMULATE_MISSING_EXTENSIONS=hires-wav,opus` makes detection (and only
//! detection) behave as if those were missing. Nothing on the iPod changes.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::OnceLock;

/// Environment variable that simulates missing extensions.
pub const SIMULATE_ENV: &str = "PODSYNC_SIMULATE_MISSING_EXTENSIONS";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtensionDef {
    pub id: &'static str,
    pub name: &'static str,
    /// The file in /Reprise/Extensions.
    pub file: &'static str,
    /// What it is needed for, finished by the file extensions in `file_exts`.
    pub needed_for: &'static str,
    /// File extensions (lower case) of the songs that need it; empty for Folder Sync and Codec.
    pub file_exts: &'static [&'static str],
}

pub const EXTENSIONS: &[ExtensionDef] = &[
    ExtensionDef {
        id: "folder-sync",
        name: "Folder Sync",
        file: "folder-sync.rvx",
        needed_for: "needed to import everything in /Music into the iPod's library",
        file_exts: &[],
    },
    ExtensionDef {
        id: "codec",
        name: "Codec (shared library)",
        file: "codec.rvx",
        needed_for: "needed by FLAC, Opus, Vorbis, WavPack and Hi-Res WAV/AIFF",
        file_exts: &[],
    },
    ExtensionDef {
        id: "flac",
        name: "FLAC",
        file: "flac.rvx",
        needed_for: "needed for .flac files",
        file_exts: &["flac"],
    },
    ExtensionDef {
        id: "opus",
        name: "Opus",
        file: "opus.rvx",
        needed_for: "needed for Opus files (.opus, .ogg, .oga)",
        file_exts: &["opus", "ogg", "oga"],
    },
    ExtensionDef {
        id: "vorbis",
        name: "Vorbis",
        file: "vorbis.rvx",
        needed_for: "needed for Vorbis files (.ogg, .oga)",
        file_exts: &["ogg", "oga"],
    },
    ExtensionDef {
        id: "wavpack",
        name: "WavPack",
        file: "wavpack.rvx",
        needed_for: "needed for .wv files",
        file_exts: &["wv"],
    },
    ExtensionDef {
        id: "hires-wav",
        name: "Hi-Res WAV/AIFF",
        file: "hires-wav.rvx",
        needed_for: "needed for hi-res .wav, .aif, .aiff files (CD-quality ones play without it)",
        file_exts: &["wav", "aif", "aiff", "aifc", "afc"],
    },
];

/// The format extensions: everything that needs Codec.
pub fn is_format(id: &str) -> bool {
    !matches!(id, "folder-sync" | "codec")
}

pub fn def(id: &str) -> Option<&'static ExtensionDef> {
    EXTENSIONS.iter().find(|d| d.id == id)
}

/// The id as detection compares it: lower case without `-` or `_` or spaces.
pub fn key(id: &str) -> String {
    id.to_lowercase().replace(['-', '_', ' '], "")
}

/// Which extensions the environment asks to simulate as missing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Simulation {
    /// Known ids that are treated as missing.
    pub missing: Vec<String>,
    /// Ids that are not in the table; ignored.
    pub unknown: Vec<String>,
    /// The ids that can be used.
    pub valid_ids: Vec<String>,
}

impl Simulation {
    pub fn active(&self) -> bool {
        !self.missing.is_empty()
    }

    /// The one warning about unknown ids, if there are any.
    pub fn warning(&self) -> Option<String> {
        (!self.unknown.is_empty()).then(|| {
            format!(
                "{SIMULATE_ENV}: ignoring unknown id(s) {}. Valid ids: {}.",
                self.unknown.join(", "),
                self.valid_ids.join(", ")
            )
        })
    }
}

/// Parses a value like `hires-wav,opus`. Unknown ids are reported, not used.
pub fn parse_simulation(value: Option<&str>) -> Simulation {
    let mut sim = Simulation {
        valid_ids: EXTENSIONS.iter().map(|d| d.id.to_string()).collect(),
        ..Default::default()
    };
    for raw in value
        .unwrap_or("")
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        match EXTENSIONS.iter().find(|d| key(d.id) == key(raw)) {
            Some(d) => {
                if !sim.missing.iter().any(|m| m == d.id) {
                    sim.missing.push(d.id.to_string());
                }
            }
            None => sim.unknown.push(raw.to_string()),
        }
    }
    sim
}

/// The simulation from the environment, read once; the warning is printed once.
pub fn simulation() -> &'static Simulation {
    static SIM: OnceLock<Simulation> = OnceLock::new();
    SIM.get_or_init(|| {
        let sim = parse_simulation(std::env::var(SIMULATE_ENV).ok().as_deref());
        if let Some(w) = sim.warning() {
            eprintln!("PodSync: {w}");
        }
        sim
    })
}

/// The extensions with an .rvx file in /Reprise/Extensions, by [`key`], whatever the simulation.
pub fn real_installed(root: &Path) -> BTreeSet<String> {
    std::fs::read_dir(root.join("Reprise/Extensions"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.to_lowercase().ends_with(".rvx") && !n.starts_with("._"))
        .map(|n| key(&n[..n.len() - 4]))
        .collect()
}

/// What detection reports: the real set minus the simulated ones.
pub fn installed_with(root: &Path, sim: &Simulation) -> BTreeSet<String> {
    let mut set = real_installed(root);
    for id in &sim.missing {
        set.remove(&key(id));
    }
    set
}

pub fn installed(root: &Path) -> BTreeSet<String> {
    installed_with(root, simulation())
}

/// Whether `id` is in a set returned by [`installed`].
pub fn has(set: &BTreeSet<String>, id: &str) -> bool {
    set.contains(&key(id))
}

/// One row of the Device screen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub id: String,
    pub name: String,
    pub file: String,
    pub needed_for: String,
    pub installed: bool,
    /// Missing only because the environment simulates it.
    pub simulated: bool,
    /// Songs on the selected iPod that need it.
    pub on_ipod: usize,
    /// Songs in the music folder on this computer that need it.
    pub in_music: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub rows: Vec<Row>,
    /// Whether the music folder was scanned; without it `in_music` says nothing.
    pub music_scanned: bool,
    pub simulation: Simulation,
}

/// The rows for the Device screen; `songs` gives (on this iPod, in the music folder) for each extension.
pub fn status(
    root: &Path,
    sim: &Simulation,
    music_scanned: bool,
    songs: &dyn Fn(&str) -> (usize, usize),
) -> Status {
    let real = real_installed(root);
    let shown = installed_with(root, sim);
    let rows = EXTENSIONS
        .iter()
        .map(|d| Row {
            id: d.id.into(),
            name: d.name.into(),
            file: d.file.into(),
            needed_for: d.needed_for.into(),
            installed: has(&shown, d.id),
            simulated: has(&real, d.id) && !has(&shown, d.id),
            on_ipod: songs(d.id).0,
            in_music: songs(d.id).1,
        })
        .collect();
    Status {
        rows,
        music_scanned,
        simulation: sim.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ipod(files: &[&str]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let ext = dir.path().join("Reprise/Extensions");
        std::fs::create_dir_all(&ext).unwrap();
        for f in files {
            std::fs::write(ext.join(f), b"RVX").unwrap();
        }
        dir
    }

    #[test]
    fn detection_reads_the_rvx_files_and_ignores_case_and_dashes() {
        let dir = ipod(&[
            "FLAC.RVX",
            "hires_wav.rvx",
            "codec.rvx",
            "._opus.rvx",
            "notes.txt",
        ]);
        let set = real_installed(dir.path());
        assert!(has(&set, "flac") && has(&set, "hires-wav") && has(&set, "codec"));
        assert!(!has(&set, "opus"), "AppleDouble files do not count");
    }

    #[test]
    fn the_simulation_hides_only_what_it_names() {
        let dir = ipod(&["flac.rvx", "opus.rvx", "hires-wav.rvx"]);
        let sim = parse_simulation(Some("hires-wav, opus"));
        let set = installed_with(dir.path(), &sim);
        assert!(has(&set, "flac") && !has(&set, "opus") && !has(&set, "hires-wav"));
        assert!(
            dir.path().join("Reprise/Extensions/opus.rvx").exists(),
            "nothing on the iPod changes"
        );
        let st = status(dir.path(), &sim, false, &|_| (0, 0));
        let opus = st.rows.iter().find(|r| r.id == "opus").unwrap();
        assert!(!opus.installed && opus.simulated);
        let flac = st.rows.iter().find(|r| r.id == "flac").unwrap();
        assert!(flac.installed && !flac.simulated);
    }

    #[test]
    fn unknown_ids_give_one_warning_with_the_valid_ids_and_are_ignored() {
        let sim = parse_simulation(Some("opus,mp3,bogus"));
        assert_eq!(sim.missing, vec!["opus"]);
        assert_eq!(sim.unknown, vec!["mp3", "bogus"]);
        let w = sim.warning().unwrap();
        assert!(
            w.contains("mp3, bogus") && w.contains("hires-wav") && w.contains("folder-sync"),
            "{w}"
        );
        assert!(parse_simulation(Some("opus")).warning().is_none());
        assert!(!parse_simulation(None).active());
    }

    #[test]
    fn every_extension_has_an_id_name_file_and_purpose() {
        assert_eq!(EXTENSIONS.len(), 7);
        for d in EXTENSIONS {
            assert!(d.file.ends_with(".rvx") && !d.needed_for.is_empty() && !d.name.is_empty());
            assert_eq!(key(&d.file[..d.file.len() - 4]), key(d.id));
        }
    }
}
