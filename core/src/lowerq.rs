//! "Lower quality to save battery": songs on the iPod that play but make the iPod convert them
//! while playing (above 48 kHz or 16-bit) are rebuilt as 16-bit FLAC at 44.1 or 48 kHz.
//!
//! The new file is always made from the ORIGINAL in the music folder, never from what is on the
//! iPod, so repeated changes never stack quality losses. Originals are never modified. The old
//! file on the iPod is replaced only after the new one is written and checked by decoding it again.

use crate::convert::{self, ConvertSpec, Mode};
use crate::fixes::{self, IpodConversion};
use crate::library::{Library, SongIndex};
use crate::media::{self, TrackInfo};
use crate::plan::human_bytes;
use crate::subject::{subject_label, Subject};
use crate::tags::TagEdit;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LowerItem {
    pub ipod: PathBuf,
    pub original: PathBuf,
    /// "/Music/Album/01 Song.flac"
    pub rel: String,
    pub file_name: String,
    /// "Convert to 16-bit/44.1 kHz FLAC (from 24-bit/96 kHz, with dither)"
    pub line: String,
    pub size_now: u64,
    pub size_after: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LowerPlan {
    /// What it is about: a song title, the album, or "N albums".
    pub subject: String,
    pub items: Vec<LowerItem>,
    /// Songs whose original was not found in the music folder; they are left alone.
    pub no_original: Vec<String>,
    /// Songs that need nothing (already 16-bit and 48 kHz or less).
    pub already_light: Vec<String>,
    pub size_now: u64,
    pub size_after: u64,
    /// One line for the preview: how many, how big before and after.
    pub summary: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LowerReport {
    pub subject: String,
    pub done: usize,
    pub total: usize,
    pub cancelled: bool,
    pub errors: Vec<String>,
    pub bytes_before: u64,
    pub bytes_after: u64,
}

fn spec_line(t: &TrackInfo, spec: &ConvertSpec) -> String {
    let mut line = format!(
        "Convert to {}-bit/{} kHz FLAC",
        spec.bits,
        convert::khz(spec.rate)
    );
    if let (Some(rate), Some(bits)) = (t.sample_rate, t.bit_depth) {
        line.push_str(&format!(" (from {bits}-bit/{} kHz", convert::khz(rate)));
        if spec.bits < bits {
            line.push_str(", with dither");
        }
        line.push(')');
    }
    line
}

/// What lowering the quality of `ipod_tracks` would do, built from the originals in `source`.
/// Reads only.
pub fn plan_lower_quality(
    root: &Path,
    album_title: &str,
    ipod_tracks: &[&TrackInfo],
    source: &Library,
) -> LowerPlan {
    let index = SongIndex::new(source);
    let originals: std::collections::HashMap<&Path, &TrackInfo> = source
        .albums
        .iter()
        .flat_map(|a| a.tracks.iter())
        .chain(source.loose.iter())
        .map(|t| (t.path.as_path(), t))
        .collect();
    let mut plan = LowerPlan::default();
    let mut subjects = Vec::new();
    for t in ipod_tracks {
        let Some(path) = index.find_original(t) else {
            plan.no_original.push(t.file_name.clone());
            continue;
        };
        let Some(original) = originals.get(path.as_path()) else {
            plan.no_original.push(t.file_name.clone());
            continue;
        };
        let Some(spec) = convert::spec_for(original, Mode::SaveBattery) else {
            plan.already_light.push(t.file_name.clone());
            continue;
        };
        let rel = t
            .path
            .strip_prefix(root)
            .map(|p| format!("/{}", crate::paths::slashed(p)))
            .unwrap_or_default();
        let after = convert::estimate_size(original, &spec);
        plan.size_now += t.size;
        plan.size_after += after;
        subjects.push(Subject::of(t, album_title));
        plan.items.push(LowerItem {
            ipod: t.path.clone(),
            original: original.path.clone(),
            rel,
            file_name: t.file_name.clone(),
            line: spec_line(original, &spec),
            size_now: t.size,
            size_after: after,
        });
    }
    plan.subject = if subjects.is_empty() {
        album_title.to_string()
    } else {
        subject_label(&subjects)
    };
    plan.summary = format!(
        "{} song{}, about {} afterwards (now {})",
        plan.items.len(),
        if plan.items.len() == 1 { "" } else { "s" },
        human_bytes(plan.size_after),
        human_bytes(plan.size_now)
    );
    plan
}

/// The tags that differ between the iPod's old copy and the freshly built file, so tag changes
/// made on the iPod (a merged album, track numbers) survive the rebuild.
fn tag_differences(old: &TrackInfo, new: &TrackInfo) -> TagEdit {
    let diff =
        |a: &Option<String>, b: &Option<String>| (a != b).then(|| a.clone().unwrap_or_default());
    TagEdit {
        title: diff(&old.title, &new.title),
        artist: diff(&old.artist, &new.artist),
        album: diff(&old.album, &new.album),
        album_artist: diff(&old.album_artist, &new.album_artist),
        genre: diff(&old.genre, &new.genre),
        year: diff(&old.year, &new.year),
        track: (old.track != new.track)
            .then(|| old.track.map(|n| n.to_string()).unwrap_or_default()),
        disc: (old.disc != new.disc).then(|| old.disc.map(|n| n.to_string()).unwrap_or_default()),
        compilation: (old.compilation != new.compilation).then_some(old.compilation),
    }
}

/// Rebuilds the planned songs. Progress goes to `progress(index, count, fraction)` like any
/// conversion; `cancel` stops after the file in progress is removed. The old file stays until the
/// new one is checked.
pub fn apply_lower_quality(
    root: &Path,
    plan: &LowerPlan,
    ipod_tracks: &[&TrackInfo],
    cancel: &AtomicBool,
    log: &mut dyn FnMut(String),
    progress: &mut dyn FnMut(usize, usize, f32),
) -> LowerReport {
    let mut report = LowerReport {
        subject: plan.subject.clone(),
        total: plan.items.len(),
        ..Default::default()
    };
    let items: Vec<IpodConversion> = plan
        .items
        .iter()
        .filter_map(|i| {
            let original = media::read_track(&i.original).ok()?;
            let spec = convert::spec_for(&original, Mode::SaveBattery)?;
            Some(IpodConversion {
                original: i.ipod.clone(),
                source: i.original.clone(),
                rel: i.rel.clone(),
                dest: i.ipod.with_extension("flac"),
                spec,
            })
        })
        .collect();
    report.bytes_before = plan.size_now;
    log(format!(
        "Lowering the quality of \"{}\" ({}) from the originals in the music folder.",
        plan.subject, plan.summary
    ));
    let (done, errors, cancelled) = fixes::convert_on_ipod(&items, cancel, log, progress);
    report.done = done;
    report.errors = errors;
    report.cancelled = cancelled;
    // Keep tag changes made on the iPod copy.
    for item in &items {
        let Some(old) = ipod_tracks.iter().find(|t| t.path == item.original) else {
            continue;
        };
        if !item.dest.exists() || (item.original != item.dest && item.original.exists()) {
            continue; // not replaced
        }
        if let Ok(new) = media::read_track(&item.dest) {
            let edit = tag_differences(old, &new);
            if !edit.is_empty() {
                if let Err(e) = crate::tags::write_checked(&item.dest, &edit, true) {
                    report.errors.push(format!("{}: {e}", item.rel));
                } else {
                    log(format!(
                        "Kept the tags of {} ({}).",
                        item.rel,
                        edit.describe().join(", ")
                    ));
                }
            }
            report.bytes_after += new.size;
        }
    }
    let _ = root;
    report
}
