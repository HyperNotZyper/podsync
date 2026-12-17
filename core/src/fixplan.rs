//! What is wrong with one album and what would fix it: the plan behind the Fix dialog.
//!
//! [`plan_fixes`] only reads. Every problem is described in plain words with what it does on the
//! iPod, and each fix comes with the exact changes it would make. [`apply_fixes`] then carries out
//! the fixes the user ticked, tag changes first (with one backup that Undo can reverse), then
//! conversions, removals and covers. Nothing is written or deleted before that.

use crate::library::{Album, IssueKind};
use crate::plan::{default_cover, CoverSource};
use crate::subject::{subject_label, Subject};
use crate::sync::{Phase, SyncProgress};
use crate::tags::{self, TagBackup, TagEdit};
use crate::trackorder::Order;
use crate::{fixes, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Side {
    /// An album on the iPod: the fixes change the copies there.
    Ipod,
    /// A new album in the music folder: tag fixes are kept and written to the copies at the sync.
    Source,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PathEdit {
    pub path: PathBuf,
    pub edit: TagEdit,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FixOption {
    /// The songs it changes; empty when it works on the album folder (a cover).
    #[serde(default)]
    pub files: Vec<PathBuf>,
    pub id: String,
    pub label: String,
    /// Exactly what changes, one line each.
    pub preview: Vec<String>,
    /// Changes tags or adds a file; never deletes or replaces music.
    pub safe: bool,
    /// For tag fixes: the edit for every file, so a new album can keep them for the sync.
    pub edits: Vec<PathEdit>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    pub id: String,
    /// What is wrong, in plain words.
    pub title: String,
    /// What it does on the iPod.
    pub consequence: String,
    /// The songs it concerns.
    pub songs: Vec<String>,
    /// The ways PodSync can fix it; empty when it cannot.
    pub options: Vec<FixOption>,
    /// The option that is ticked at first. `None` when the user has to choose.
    pub default_option: Option<String>,
    /// Said instead of a fix button: what to do, or what PodSync does by itself.
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FixPlan {
    pub album_id: String,
    pub title: String,
    pub side: Side,
    pub problems: Vec<Problem>,
    /// A cover.jpg in the music folder for the same album, used when the iPod copy has none.
    #[serde(skip)]
    pub source_cover: Option<std::path::PathBuf>,
}

impl FixPlan {
    pub fn fixable(&self) -> bool {
        self.problems.iter().any(|p| !p.options.is_empty())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    pub problem: String,
    pub option: String,
}

/// What a run of fixes did.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FixReport {
    pub problems_fixed: usize,
    /// Files whose tags changed, were converted or were written.
    pub files_changed: usize,
    pub converted: usize,
    pub removed: usize,
    pub covers: usize,
    /// What the fixes were about: the song title for one song, otherwise the album.
    #[serde(default)]
    pub subject: String,
    pub backup: Option<TagBackup>,
    pub cancelled: bool,
    /// What was done and what was not, for the summary.
    pub done: Vec<String>,
    pub not_done: Vec<String>,
    pub errors: Vec<String>,
}

/// One line per song a conversion would change, then a total with the expected size.
pub fn convert_preview(
    tracks: &[&crate::media::TrackInfo],
    mode: crate::convert::Mode,
) -> Vec<String> {
    let mut lines = Vec::new();
    let (mut now, mut after) = (0u64, 0u64);
    for t in tracks {
        let Some(spec) = crate::convert::spec_for(t, mode) else {
            continue;
        };
        let mut line = format!(
            "{}: Convert to {}-bit/{} kHz",
            t.file_name,
            spec.bits,
            crate::convert::khz(spec.rate)
        );
        let mut why = Vec::new();
        if spec.downmix {
            line.push_str(" stereo");
            why.push(format!(
                "mixed down from {} channels",
                t.channels.unwrap_or(2)
            ));
        } else if let (Some(rate), Some(bits)) = (t.sample_rate, t.bit_depth) {
            line.push_str(" FLAC");
            why.push(format!("from {bits}-bit/{} kHz", crate::convert::khz(rate)));
        }
        if t.bit_depth.is_some_and(|b| spec.bits < b) {
            why.push("with dither".into());
        }
        if !why.is_empty() {
            line.push_str(&format!(" ({})", why.join(", ")));
        }
        lines.push(line);
        now += t.size;
        after += crate::convert::estimate_size(t, &spec);
    }
    if !lines.is_empty() {
        lines.push(format!(
            "{}, about {} afterwards (now {})",
            plural(lines.len(), "song", "songs"),
            crate::plan::human_bytes(after),
            crate::plan::human_bytes(now)
        ));
    }
    lines
}

/// What the chosen fixes are about: the one song they touch, the album otherwise.
pub fn subject_of_choices(album: &Album, chosen: &[&FixOption]) -> String {
    subject_of_paths(album, chosen.iter().flat_map(|o| o.files.iter()))
}

/// What an action on these songs of an album is about; the album itself when it names no song.
pub fn subject_of_paths<'a>(album: &Album, paths: impl Iterator<Item = &'a PathBuf>) -> String {
    let files: BTreeSet<&PathBuf> = paths.collect();
    let items: Vec<Subject> = album
        .tracks
        .iter()
        .filter(|t| files.contains(&t.path))
        .map(|t| Subject::of(t, &album.title))
        .collect();
    if items.is_empty() {
        album.title.clone()
    } else {
        subject_label(&items)
    }
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

fn most_common(values: impl Iterator<Item = String>) -> Option<String> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for v in values.filter(|v| !v.trim().is_empty()) {
        *counts.entry(v).or_default() += 1;
    }
    counts.into_iter().max_by_key(|(_, n)| *n).map(|(v, _)| v)
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The edit that merges an album: the most common ALBUM and ALBUMARTIST, no COMPILATION flag.
/// Only the songs that differ get an edit.
fn merge_edits(album: &Album) -> (Vec<PathEdit>, Vec<String>) {
    let title = most_common(album.tracks.iter().filter_map(|t| t.album.clone()))
        .unwrap_or_else(|| album.title.clone());
    let artist = most_common(album.tracks.iter().map(|t| t.effective_album_artist()))
        .unwrap_or_else(|| album.artist.clone());
    let mut edits = Vec::new();
    let (mut n_album, mut n_artist, mut n_comp) = (0, 0, 0);
    for t in &album.tracks {
        let mut edit = TagEdit::default();
        if t.album.as_deref() != Some(title.as_str()) {
            edit.album = Some(title.clone());
            n_album += 1;
        }
        if t.album_artist.as_deref() != Some(artist.as_str()) {
            edit.album_artist = Some(artist.clone());
            n_artist += 1;
        }
        if t.compilation {
            edit.compilation = Some(false);
            n_comp += 1;
        }
        if !edit.is_empty() {
            edits.push(PathEdit {
                path: t.path.clone(),
                edit,
            });
        }
    }
    let mut preview = Vec::new();
    if n_album > 0 {
        preview.push(format!(
            "Set ALBUM to {title} on {}",
            plural(n_album, "song", "songs")
        ));
    }
    if n_artist > 0 {
        preview.push(format!(
            "Set ALBUMARTIST to {artist} on {}",
            plural(n_artist, "song", "songs")
        ));
    }
    if n_comp > 0 {
        preview.push(format!(
            "Remove COMPILATION on {}",
            plural(n_comp, "song", "songs")
        ));
    }
    (edits, preview)
}

/// What is wrong with an album and how it can be fixed. `installed` is the set of extension ids
/// on the iPod (`None` when it is not known, which says nothing about extensions).
pub fn plan_fixes(
    album: &Album,
    side: Side,
    root: Option<&Path>,
    installed: Option<&BTreeSet<String>>,
    source_cover: Option<&Path>,
) -> FixPlan {
    let mut problems = Vec::new();
    let tracks = &album.tracks;
    let on_ipod = side == Side::Ipod;

    // Track numbers.
    match &album.order {
        Order::Fine => {}
        Order::FromNames { .. } => {
            let changes = album.order.changes(tracks);
            if !changes.is_empty() {
                let note = (!on_ipod).then(|| "The track numbers are also written automatically when you sync.".to_string());
                problems.push(Problem {
                    id: "track-numbers".into(),
                    title: "Track numbers are missing".into(),
                    consequence: "The iPod may play the songs in the wrong order.".into(),
                    songs: changes.iter().map(|n| n.file_name.clone()).collect(),
                    options: vec![FixOption { files: Vec::new(),
                        id: "from-names".into(),
                        label: "Write the track numbers from the file names".into(),
                        preview: changes.iter().map(|n| format!("{}: {}", n.file_name, n.describe())).collect(),
                        safe: true,
                        edits: changes.iter().map(|n| PathEdit { path: n.path.clone(), edit: n.edit() }).collect(),
                    }],
                    default_option: Some("from-names".into()),
                    note,
                });
            }
        }
        Order::Unclear { reason } => problems.push(Problem {
            id: "track-numbers".into(),
            title: "Track numbers are missing".into(),
            consequence: "The iPod may play the songs in the wrong order.".into(),
            songs: tracks.iter().map(|t| t.file_name.clone()).collect(),
            options: Vec::new(),
            default_option: None,
            note: Some(format!("PodSync cannot take the order from the file names: {reason}. Use Edit tags to number the songs.")),
        }),
    }

    // The iPod would show the album twice.
    if let Some(issue) = album.issue(&IssueKind::Split) {
        let (edits, preview) = merge_edits(album);
        let shown = issue
            .message
            .split_whitespace()
            .find_map(|w| w.parse::<usize>().ok())
            .unwrap_or(2);
        problems.push(Problem {
            id: "split".into(),
            title: format!("Album would be split in {}", if shown == 2 { "two".to_string() } else { shown.to_string() }),
            consequence: "The songs differ in ALBUM, ALBUMARTIST or COMPILATION, so the iPod lists them as separate albums.".into(),
            songs: edits.iter().map(|e| name_of(&e.path)).collect(),
            options: vec![FixOption { files: Vec::new(),
                id: "merge".into(),
                label: "Merge into one album".into(),
                preview,
                safe: true,
                edits,
            }],
            default_option: Some("merge".into()),
            note: None,
        });
    }

    // Songs the iPod cannot play.
    let broken: Vec<_> = tracks
        .iter()
        .filter(|t| crate::media::track_problems(t).iter().any(|p| p.skips()))
        .collect();
    if !broken.is_empty() {
        if on_ipod {
            let mut remove = Vec::new();
            let mut left_alone = 0;
            let playable = convert_preview(&broken, crate::convert::Mode::Unplayable);
            let battery = convert_preview(&broken, crate::convert::Mode::SaveBattery);
            for t in &broken {
                remove.push(format!("{}: remove from the iPod", t.file_name));
                if crate::convert::spec_for(t, crate::convert::Mode::Unplayable).is_none() {
                    left_alone += 1;
                }
            }
            let mut options = Vec::new();
            if !playable.is_empty() {
                options.push(FixOption {
                    files: Vec::new(),
                    id: "convert".into(),
                    label: "Make it playable".into(),
                    preview: playable,
                    safe: false,
                    edits: Vec::new(),
                });
                options.push(FixOption {
                    files: Vec::new(),
                    id: "convert-battery".into(),
                    label: "Save battery".into(),
                    preview: battery,
                    safe: false,
                    edits: Vec::new(),
                });
            }
            options.push(FixOption {
                files: Vec::new(),
                id: "remove".into(),
                label: "Remove from iPod".into(),
                preview: remove,
                safe: false,
                edits: Vec::new(),
            });
            problems.push(Problem {
                id: "unplayable".into(),
                title: format!("{} cannot be played", plural(broken.len(), "song", "songs")),
                consequence: "The iPod skips these songs: they are on it but never play. Music above 48 kHz or above 16-bit makes the iPod convert it while playing, which uses more battery.".into(),
                songs: broken
                    .iter()
                    .map(|t| format!("{} ({})", t.file_name, crate::media::quality_label(t)))
                    .collect(),
                default_option: options.iter().any(|o| o.id == "convert").then(|| "convert".to_string()),
                options,
                note: (left_alone > 0).then(|| {
                    format!(
                        "PodSync cannot convert {} of them; they can only be removed.",
                        plural(left_alone, "song", "songs")
                    )
                }),
            });
        } else {
            problems.push(Problem {
                id: "unplayable".into(),
                title: format!("{} cannot be played", plural(broken.len(), "song", "songs")),
                consequence: "The iPod would skip these songs.".into(),
                songs: broken
                    .iter()
                    .map(|t| format!("{} ({})", t.file_name, crate::media::quality_label(t)))
                    .collect(),
                options: Vec::new(),
                default_option: None,
                note: Some("PodSync asks whether to convert or skip them when you sync.".into()),
            });
        }
    }

    // Cover.
    if album.issue(&IssueKind::CoverNotSafe).is_some() && on_ipod {
        if let Some(file) = &album.cover_file {
            problems.push(Problem {
                id: "cover-unsafe".into(),
                title: "cover.jpg may show broken".into(),
                consequence: "The iPod can show a progressive or very large cover as a broken picture.".into(),
                songs: Vec::new(),
                options: vec![FixOption { files: Vec::new(),
                    id: "convert-cover".into(),
                    label: "Make a safe cover.jpg".into(),
                    preview: vec![format!(
                        "Convert {} to a 320x320 baseline JPEG; the old file is kept as {}.original",
                        name_of(file),
                        name_of(file)
                    )],
                    safe: true,
                    edits: Vec::new(),
                }],
                default_option: Some("convert-cover".into()),
                note: None,
            });
        }
    }
    if album.issue(&IssueKind::MixedCovers).is_some() {
        problems.push(Problem {
            id: "mixed-covers".into(),
            title: "The songs carry different covers".into(),
            consequence: "PodSync cannot know which one the album should show.".into(),
            songs: Vec::new(),
            options: Vec::new(),
            default_option: None,
            note: Some("Choose the cover with “Choose other cover…” in the album.".into()),
        });
    } else if album.cover_file.is_none() && album.issue(&IssueKind::NoCover).is_some() {
        let source = default_cover(album).or_else(|| {
            source_cover.map(|p| CoverSource::File {
                path: p.to_path_buf(),
            })
        });
        let from_music =
            album.tracks.iter().all(|t| t.pictures.is_empty()) && source_cover.is_some();
        let can = on_ipod && source.is_some() && album.folder.is_some();
        problems.push(Problem {
            id: "no-cover".into(),
            title: if on_ipod { "No cover.jpg in the iPod folder".into() } else { "No cover.jpg".into() },
            consequence: if from_music { "The copy on the iPod has no cover.jpg, so the album shows without a cover. Your music folder has one.".into() } else { "The album shows without a cover on the iPod.".into() },
            songs: Vec::new(),
            options: if can {
                vec![FixOption { files: Vec::new(),
                    id: "cover".into(),
                    label: "Write cover.jpg".into(),
                    preview: vec![format!(
                        "Write cover.jpg (320x320 baseline JPEG) from {}",
                        source.as_ref().map(|s| s.describe()).unwrap_or_default()
                    )],
                    safe: true,
                    edits: Vec::new(),
                }]
            } else {
                Vec::new()
            },
            default_option: can.then(|| "cover".to_string()),
            note: if can {
                None
            } else if !on_ipod && source.is_some() {
                Some("PodSync writes a cover.jpg from the songs when you sync.".into())
            } else {
                Some("No picture was found in the folder or in the songs. Choose one with “Choose other cover…”.".into())
            },
        });
    }

    // Extensions the songs need and the iPod lacks: PodSync installs nothing.
    if let Some(installed) = installed {
        let mut missing: BTreeMap<&str, (String, usize)> = BTreeMap::new();
        for t in tracks {
            if let Some(id) = t.needs.as_deref() {
                if let Some((id, name)) = crate::playback::FORMAT_EXTENSIONS
                    .iter()
                    .find(|(e, _)| *e == id)
                {
                    if !installed.contains(&id.replace('-', "")) {
                        missing.entry(id).or_insert((name.to_string(), 0)).1 += 1;
                    }
                }
            }
        }
        for (id, (name, songs)) in missing {
            problems.push(Problem {
                id: format!("extension-{id}"),
                title: format!("The {name} extension is not installed on the iPod"),
                consequence: format!(
                    "{} stay at 0:00 until it is installed.",
                    plural(songs, "song", "songs")
                ),
                songs: Vec::new(),
                options: Vec::new(),
                default_option: None,
                note: Some(
                    "PodSync installs nothing. Install it with the RepriseOS Installer.".into(),
                ),
            });
        }
    }
    let _ = root;

    // Anything else that is a warning and was not covered above.
    for issue in &album.issues {
        let covered = matches!(
            issue.kind,
            IssueKind::Split
                | IssueKind::TrackNumbers
                | IssueKind::NoCover
                | IssueKind::MixedCovers
                | IssueKind::CoverNotSafe
                | IssueKind::Converted
                | IssueKind::TooManyChannels
                | IssueKind::SampleRateTooHigh
                | IssueKind::Unplayable
        );
        if !covered && issue.severity == crate::library::Severity::Warning {
            problems.push(Problem {
                id: format!("other-{}", problems.len()),
                title: issue.message.clone(),
                consequence: String::new(),
                songs: issue.tracks.iter().map(|p| name_of(p)).collect(),
                options: Vec::new(),
                default_option: None,
                note: Some("PodSync cannot fix this by itself.".into()),
            });
        }
    }

    // Which songs each fix touches, for what dialogs and logs call the action.
    let broken_paths: Vec<PathBuf> = tracks
        .iter()
        .filter(|t| crate::media::track_problems(t).iter().any(|p| p.skips()))
        .map(|t| t.path.clone())
        .collect();
    for option in problems.iter_mut().flat_map(|p| p.options.iter_mut()) {
        option.files = match option.id.as_str() {
            "convert" | "convert-battery" => tracks
                .iter()
                .filter(|t| {
                    broken_paths.contains(&t.path)
                        && crate::convert::spec_for(t, crate::convert::Mode::Unplayable).is_some()
                })
                .map(|t| t.path.clone())
                .collect(),
            "remove" => broken_paths.clone(),
            _ => option.edits.iter().map(|e| e.path.clone()).collect(),
        };
    }
    FixPlan {
        album_id: album.id.clone(),
        title: album.title.clone(),
        side,
        problems,
        source_cover: source_cover.map(Path::to_path_buf),
    }
}

fn merge_edit(into: &mut TagEdit, from: &TagEdit) {
    macro_rules! take {
        ($f:ident) => {
            if from.$f.is_some() {
                into.$f = from.$f.clone();
            }
        };
    }
    take!(title);
    take!(artist);
    take!(album);
    take!(album_artist);
    take!(genre);
    take!(year);
    take!(track);
    take!(disc);
    take!(compilation);
}

/// The subject of the fixes the user chose, before they run (for the progress dialog and log).
pub fn subject_for_choices(album: &Album, plan: &FixPlan, choices: &[Choice]) -> String {
    let options: Vec<&FixOption> = choices
        .iter()
        .filter_map(|c| {
            plan.problems
                .iter()
                .find(|p| p.id == c.problem)?
                .options
                .iter()
                .find(|o| o.id == c.option)
        })
        .collect();
    subject_of_choices(album, &options)
}

/// Carries out the chosen fixes for an album on the iPod. The choices come from the dialog, which
/// showed their previews first; a choice that names nothing PodSync can do is reported, not run.
#[allow(clippy::too_many_arguments)]
pub fn apply_fixes(
    root: &Path,
    album: &Album,
    plan: &FixPlan,
    choices: &[Choice],
    backups: &Path,
    cancel: &AtomicBool,
    log: &mut dyn FnMut(String),
    progress: &mut dyn FnMut(SyncProgress),
) -> Result<FixReport> {
    let mut report = FixReport::default();
    let mut tag_edits: BTreeMap<PathBuf, TagEdit> = BTreeMap::new();
    let mut convert = Vec::new();
    let mut remove: Vec<PathBuf> = Vec::new();
    let mut cover: Option<&str> = None;
    let mut chosen: Vec<(&Problem, &FixOption)> = Vec::new();
    for c in choices {
        let Some(problem) = plan.problems.iter().find(|p| p.id == c.problem) else {
            report
                .errors
                .push(format!("Unknown problem {}.", c.problem));
            continue;
        };
        let Some(option) = problem.options.iter().find(|o| o.id == c.option) else {
            report
                .errors
                .push(format!("Unknown fix {} for {}.", c.option, problem.title));
            continue;
        };
        chosen.push((problem, option));
    }
    for (problem, option) in &chosen {
        for e in &option.edits {
            merge_edit(tag_edits.entry(e.path.clone()).or_default(), &e.edit);
        }
        match option.id.as_str() {
            "convert" | "convert-battery" => {
                let mode = if option.id == "convert" {
                    crate::convert::Mode::Unplayable
                } else {
                    crate::convert::Mode::SaveBattery
                };
                let items = fixes::plan_convert_on_ipod(
                    root,
                    &crate::library::Library {
                        albums: vec![album.clone()],
                        root: root.to_path_buf(),
                        ..Default::default()
                    },
                    mode,
                );
                convert.extend(items);
            }
            "remove" => {
                remove.extend(
                    album
                        .tracks
                        .iter()
                        .filter(|t| crate::media::track_problems(t).iter().any(|p| p.skips()))
                        .map(|t| t.path.clone()),
                );
            }
            "cover" | "convert-cover" => {
                cover = Some(if option.id == "cover" {
                    "cover"
                } else {
                    "convert-cover"
                })
            }
            _ => {}
        }
        let _ = problem;
    }
    let subject = subject_of_choices(album, &chosen.iter().map(|(_, o)| *o).collect::<Vec<_>>());
    report.subject = subject.clone();
    // A song that is going to be removed needs no tag change; one that is converted keeps its tags.
    tag_edits.retain(|p, _| !remove.contains(p));
    let mut failed: BTreeSet<&str> = BTreeSet::new();

    if !tag_edits.is_empty() {
        let edits: Vec<_> = tag_edits.into_iter().collect();
        let desc = format!("Fix \"{subject}\"");
        match tags::apply_with_backup_run(&edits, backups, &desc, &|_| true, cancel, log, progress)
        {
            Ok(out) => {
                report.files_changed += out.done;
                if out.cancelled {
                    report.cancelled = true;
                    report
                        .done
                        .push(format!("Changed tags of {} of {}", out.done, out.total));
                    report.not_done.push(format!(
                        "{} were left as they were",
                        plural(out.total - out.done, "song", "songs")
                    ));
                } else {
                    report.done.push(format!(
                        "Changed tags of {}",
                        plural(out.done, "song", "songs")
                    ));
                }
                report.backup = out.backup;
            }
            Err(e) => {
                report.errors.push(e);
                for (p, o) in &chosen {
                    if !o.edits.is_empty() {
                        failed.insert(p.id.as_str());
                    }
                }
            }
        }
    }

    if !convert.is_empty() && !report.cancelled {
        let sizes: Vec<u64> = convert
            .iter()
            .map(|c| {
                album
                    .tracks
                    .iter()
                    .find(|t| t.path == c.original)
                    .map(|t| t.size)
                    .unwrap_or(0)
            })
            .collect();
        let total: u64 = sizes.iter().sum();
        let mut tracker = crate::progress::Tracker::new();
        let n = convert.len();
        let mut last_index = 0usize;
        let (done, errors, cancelled) =
            fixes::convert_on_ipod(&convert, cancel, log, &mut |i, count, fraction| {
                let before: u64 = sizes[..i.saturating_sub(1)].iter().sum();
                let current = (sizes.get(i.saturating_sub(1)).copied().unwrap_or(0) as f64
                    * fraction as f64) as u64;
                last_index = i;
                progress(SyncProgress {
                    phase: Phase::Convert,
                    file: String::new(),
                    index: i.saturating_sub(1),
                    count,
                    bytes_done: before + current,
                    bytes_total: total,
                    convert_index: i,
                    convert_count: n,
                    eta_secs: tracker.tick(before + current, total, i.saturating_sub(1)),
                });
            });
        let _ = last_index;
        report.converted = done;
        report.files_changed += done;
        report.errors.extend(errors);
        if done > 0 {
            report
                .done
                .push(format!("Converted {}", plural(done, "song", "songs")));
        }
        if cancelled {
            report.cancelled = true;
            report.not_done.push(format!(
                "{} not converted",
                plural(n - done, "song", "songs")
            ));
        } else if done < n {
            failed.insert("unplayable");
        }
    }

    if !remove.is_empty() && !report.cancelled {
        let (removed, errors) = fixes::remove_tracks(root, &remove);
        report.removed = removed;
        report.errors.extend(errors);
        if removed > 0 {
            log(format!(
                "Removed {} from the iPod (\"{subject}\").",
                plural(removed, "song", "songs")
            ));
            report.done.push(format!(
                "Removed {} from the iPod",
                plural(removed, "song", "songs")
            ));
        }
    }

    if let Some(kind) = cover {
        if !report.cancelled {
            let problem = if kind == "cover" {
                "no-cover"
            } else {
                "cover-unsafe"
            };
            // The picture comes from the music folder first, then from the iPod (see coverfix).
            let ipod_lib = crate::library::Library {
                albums: vec![album.clone()],
                root: root.to_path_buf(),
                ..Default::default()
            };
            let music_lib = plan.source_cover.as_ref().map(|p| {
                let mut a = album.clone();
                a.tracks.clear();
                a.cover_file = Some(p.clone());
                crate::library::Library {
                    albums: vec![a],
                    ..Default::default()
                }
            });
            let request = crate::coverfix::CoverRequest {
                album_id: album.id.clone(),
                profile: crate::cover::Profile::A,
                rewrite: false,
                force: true,
            };
            let cplan =
                crate::coverfix::plan_cover_fixes(&ipod_lib, music_lib.as_ref(), &[request]);
            if cplan.items.is_empty() {
                report.errors.push(cplan.skipped.join(" "));
                failed.insert(problem);
            } else {
                let out = crate::coverfix::apply_cover_fixes(
                    &cplan,
                    backups,
                    report.backup.take(),
                    cancel,
                    log,
                    &mut |_, _, _| {},
                );
                report.backup = out.backup;
                report.covers += out.done;
                report.files_changed += out.done;
                report.errors.extend(out.errors.iter().cloned());
                if out.done > 0 {
                    report
                        .done
                        .push("Wrote cover.jpg (the old one is in Undo)".into());
                } else {
                    failed.insert(problem);
                }
            }
        }
    }

    if report.cancelled {
        report
            .not_done
            .push("Nothing else was changed after you stopped".into());
    }
    report.problems_fixed = chosen
        .iter()
        .filter(|(p, _)| !failed.contains(p.id.as_str()))
        .count()
        .saturating_sub(if report.cancelled { chosen.len() } else { 0 });
    log(format!(
        "Fixed {} of \"{}\": {} changed.{}",
        plural(report.problems_fixed, "problem", "problems"),
        subject,
        plural(report.files_changed, "file", "files"),
        if report.cancelled {
            " Stopped early."
        } else {
            ""
        }
    ));
    Ok(report)
}
