//! Track order from file names, for albums whose TRACKNUMBER tags are missing, empty or
//! duplicated: "001_DEMON'S_SHOT.flac", "01 - Intro.flac", "1. Intro.flac", "01) Intro.flac",
//! and disc-and-track names such as "1-03 Intro.flac" or "CD2 05 Intro.flac".
//!
//! The numbers are only trusted when every file name has one and they are unique and plausible.
//! Otherwise nothing is guessed and the album gets an issue instead.

use crate::media::TrackInfo;
use crate::tags::TagEdit;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// A number read from a file name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed {
    pub disc: Option<u32>,
    pub track: u32,
    /// The digits as written: "001" or "1-03".
    pub text: String,
}

fn digits(s: &str) -> &str {
    let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    &s[..end]
}

fn is_separator(c: char) -> bool {
    matches!(c, ' ' | '_' | '.' | '-' | ')' | '(')
}

/// Reads the track (and disc) number at the start of a file name, extension included or not.
pub fn parse_file_name(file_name: &str) -> Option<Parsed> {
    let stem = Path::new(file_name)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| file_name.to_string());
    let s = stem.trim();
    let lower = s.to_ascii_lowercase();

    // "CD2 05 Title", "Disc 2 - 05", "disk2_05".
    for prefix in ["disc", "disk", "cd"] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            let rest = rest.trim_start_matches(is_separator);
            let d = digits(rest);
            if d.is_empty() || d.len() > 2 {
                continue;
            }
            let after = &rest[d.len()..];
            let tail = after.trim_start_matches(is_separator);
            let t = digits(tail);
            // At least one separator between the numbers, and the track not glued to letters.
            if after.len() == tail.len() || t.is_empty() || t.len() > 3 {
                continue;
            }
            let next = tail[t.len()..].chars().next();
            if next.is_some_and(|c| !is_separator(c)) {
                continue;
            }
            return Some(Parsed {
                disc: d.parse().ok(),
                track: t.parse().ok()?,
                text: format!("{d}-{t}"),
            });
        }
    }

    let first = digits(s);
    if first.is_empty() || first.len() > 3 {
        return None;
    }
    let rest = &s[first.len()..];
    // "1-03 Title": disc and track.
    if first.len() <= 2 {
        if let Some(after) = rest.strip_prefix('-') {
            let t = digits(after);
            if !t.is_empty()
                && t.len() <= 3
                && after[t.len()..].chars().next().is_none_or(is_separator)
            {
                return Some(Parsed {
                    disc: first.parse().ok(),
                    track: t.parse().ok()?,
                    text: format!("{first}-{t}"),
                });
            }
        }
    }
    // "001_Title", "01 - Title", "1. Title", "01) Title".
    match rest.chars().next() {
        None => {}
        Some(c) if is_separator(c) => {}
        Some(_) => return None,
    }
    Some(Parsed {
        disc: None,
        track: first.parse().ok()?,
        text: first.to_string(),
    })
}

/// One file whose tags would change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Numbering {
    pub path: PathBuf,
    pub file_name: String,
    /// The number as written in the file name: "001" or "1-03".
    pub from: String,
    pub track: u32,
    pub disc: Option<u32>,
}

impl Numbering {
    /// The tag edit that gives the file its number.
    pub fn edit(&self) -> TagEdit {
        TagEdit {
            track: Some(self.track.to_string()),
            disc: self.disc.map(|d| d.to_string()),
            ..Default::default()
        }
    }

    /// "Track number from file name: 001 → 1" (with the disc when it is set too).
    pub fn describe(&self) -> String {
        match self.disc {
            Some(d) => format!(
                "Track number from file name: {} → disc {d}, track {}",
                self.from, self.track
            ),
            None => format!(
                "Track number from file name: {} → {}",
                self.from, self.track
            ),
        }
    }
}

/// What the file names say about an album's order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", tag = "state")]
pub enum Order {
    /// The tags are fine: every song has a number and none is used twice.
    #[default]
    Fine,
    /// The tags are missing or duplicated and the file names give a clear order.
    FromNames {
        /// Every file of the album with the number its name gives, in play order.
        numbers: Vec<Numbering>,
    },
    /// The tags are missing or duplicated and the file names do not help.
    Unclear { reason: String },
}

fn tag_key(t: &TrackInfo) -> Option<(u32, u32)> {
    t.track.filter(|n| *n > 0).map(|n| (t.disc.unwrap_or(0), n))
}

/// Whether the tags alone give every song its own place.
pub fn tags_are_fine(tracks: &[TrackInfo]) -> bool {
    let keys: Vec<_> = tracks.iter().map(tag_key).collect();
    if keys.iter().any(Option::is_none) {
        return false;
    }
    let set: BTreeSet<_> = keys.iter().flatten().collect();
    set.len() == keys.len()
}

/// Looks at an album's songs. A single song never has an order problem.
pub fn check(tracks: &[TrackInfo]) -> Order {
    if tracks.len() < 2 || tags_are_fine(tracks) {
        return Order::Fine;
    }
    let unclear = |reason: &str| Order::Unclear {
        reason: reason.into(),
    };
    let parsed: Vec<Option<Parsed>> = tracks
        .iter()
        .map(|t| parse_file_name(&t.file_name))
        .collect();
    if parsed.iter().any(Option::is_none) {
        return unclear("not every file name starts with a track number");
    }
    let parsed: Vec<Parsed> = parsed.into_iter().flatten().collect();
    if parsed.iter().any(|p| p.track == 0) {
        return unclear("a file name starts with track number 0");
    }
    let with_disc = parsed.iter().filter(|p| p.disc.is_some()).count();
    if with_disc != 0 && with_disc != parsed.len() {
        return unclear(
            "some file names give a disc and a track number and some only a track number",
        );
    }
    // The disc of each song: from its name, else from its DISCNUMBER tag, else none.
    let mut rows: Vec<(u32, &TrackInfo, &Parsed)> = tracks
        .iter()
        .zip(&parsed)
        .map(|(t, p)| (p.disc.or(t.disc).unwrap_or(0), t, p))
        .collect();
    let mut seen = BTreeSet::new();
    if !rows.iter().all(|(d, _, p)| seen.insert((*d, p.track))) {
        return unclear("two file names give the same track number");
    }
    let mut per_disc: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for (d, _, p) in &rows {
        per_disc.entry(*d).or_default().push(p.track);
    }
    for numbers in per_disc.values() {
        let max = numbers.iter().copied().max().unwrap_or(0) as usize;
        if max > (numbers.len() * 3).max(numbers.len() + 25) {
            return unclear("the numbers in the file names do not look like a track order");
        }
    }
    rows.sort_by_key(|(d, _, p)| (*d, p.track));
    let numbers = rows
        .into_iter()
        .map(|(_, t, p)| Numbering {
            path: t.path.clone(),
            file_name: t.file_name.clone(),
            from: p.text.clone(),
            track: p.track,
            disc: p.disc,
        })
        .collect();
    Order::FromNames { numbers }
}

impl Order {
    /// The files whose tags would change: the ones that lack the number or have another one.
    pub fn changes(&self, tracks: &[TrackInfo]) -> Vec<Numbering> {
        let Order::FromNames { numbers } = self else {
            return Vec::new();
        };
        numbers
            .iter()
            .filter(|n| {
                tracks.iter().find(|t| t.path == n.path).is_some_and(|t| {
                    t.track != Some(n.track) || n.disc.is_some_and(|d| t.disc != Some(d))
                })
            })
            .cloned()
            .collect()
    }

    /// Position of a file in play order, when the names decided it.
    pub fn position(&self, path: &Path) -> Option<(u32, u32)> {
        match self {
            Order::FromNames { numbers } => numbers
                .iter()
                .find(|n| n.path == path)
                .map(|n| (n.disc.unwrap_or(0), n.track)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(name: &str) -> Option<(Option<u32>, u32)> {
        parse_file_name(name).map(|p| (p.disc, p.track))
    }

    fn track(name: &str, tag: Option<u32>, disc: Option<u32>) -> TrackInfo {
        TrackInfo {
            path: PathBuf::from("/m").join(name),
            file_name: name.into(),
            track: tag,
            disc,
            ..Default::default()
        }
    }

    #[test]
    fn the_usual_patterns() {
        assert_eq!(parse("001_DEMON'S_SHOT.flac"), Some((None, 1)));
        assert_eq!(parse("010_MAD_WAKE.flac"), Some((None, 10)));
        assert_eq!(parse("01 - Intro.flac"), Some((None, 1)));
        assert_eq!(parse("1. Intro.flac"), Some((None, 1)));
        assert_eq!(parse("01) Intro.flac"), Some((None, 1)));
        assert_eq!(parse("07-Intro.flac"), Some((None, 7)));
        assert_eq!(parse("12.flac"), Some((None, 12)));
        assert_eq!(parse("1-03 Intro.flac"), Some((Some(1), 3)));
        assert_eq!(parse("2-05_Intro.flac"), Some((Some(2), 5)));
        assert_eq!(parse("CD2 05 Intro.flac"), Some((Some(2), 5)));
        assert_eq!(parse("cd1_12_Song.flac"), Some((Some(1), 12)));
        assert_eq!(parse("Disc 2 - 05 - Song.flac"), Some((Some(2), 5)));
        assert_eq!(
            parse_file_name("001_DEMON'S_SHOT.flac").unwrap().text,
            "001"
        );
        assert_eq!(parse_file_name("1-03 Intro.flac").unwrap().text, "1-03");
    }

    #[test]
    fn names_without_a_number_or_with_one_that_is_not_one() {
        assert_eq!(parse("Intro.flac"), None);
        assert_eq!(parse("2019 Live.flac"), None, "four digits are a year");
        assert_eq!(parse("01Intro.flac"), None, "a number glued to a word");
        assert_eq!(parse("1st Song.flac"), None);
        assert_eq!(parse("CD Rom.flac"), None);
    }

    #[test]
    fn the_soundtrack_without_track_numbers_gets_its_order_from_the_names() {
        let names = [
            "001_DEMON'S_SHOT.flac",
            "002_BAD_TRICK.flac",
            "003_Goddess.flac",
            "004_Rise.flac",
            "005_Night.flac",
            "006_Day.flac",
            "007_Shot.flac",
            "008_Trick.flac",
            "009_END.flac",
            "010_MAD_WAKE.flac",
        ];
        // Listed in the wrong order and without any tag.
        let mut tracks: Vec<_> = names.iter().rev().map(|n| track(n, None, None)).collect();
        tracks.swap(2, 5);
        let order = check(&tracks);
        let Order::FromNames { numbers } = &order else {
            panic!("{order:?}")
        };
        assert_eq!(numbers.len(), 10);
        assert_eq!(numbers[0].file_name, "001_DEMON'S_SHOT.flac");
        assert_eq!(
            numbers[0].describe(),
            "Track number from file name: 001 → 1"
        );
        assert_eq!(numbers[9].file_name, "010_MAD_WAKE.flac");
        assert_eq!(
            numbers[9].describe(),
            "Track number from file name: 010 → 10"
        );
        assert_eq!(numbers[0].edit().track.as_deref(), Some("1"));
        assert_eq!(
            numbers[0].edit().disc,
            None,
            "no disc in the name, so the disc tag is left alone"
        );
        assert_eq!(order.changes(&tracks).len(), 10);
    }

    #[test]
    fn duplicate_tags_are_replaced_and_correct_ones_are_left_alone() {
        // Every song says track 1.
        let tracks = vec![
            track("01 A.flac", Some(1), None),
            track("02 B.flac", Some(1), None),
            track("03 C.flac", Some(1), None),
        ];
        let order = check(&tracks);
        assert!(matches!(order, Order::FromNames { .. }));
        let changes = order.changes(&tracks);
        assert_eq!(
            changes.iter().map(|c| c.track).collect::<Vec<_>>(),
            vec![2, 3],
            "the first already says 1"
        );
        // Good tags: nothing to do, whatever the names say.
        let fine = vec![
            track("x.flac", Some(2), None),
            track("y.flac", Some(1), None),
        ];
        assert_eq!(check(&fine), Order::Fine);
        // A missing number on one song is a problem too.
        let some = vec![
            track("01 A.flac", Some(1), None),
            track("02 B.flac", None, None),
        ];
        assert!(matches!(check(&some), Order::FromNames { .. }));
        assert_eq!(check(&some).changes(&some).len(), 1);
    }

    #[test]
    fn two_discs_come_from_disc_and_track_names() {
        let tracks = vec![
            track("2-01 C.flac", None, None),
            track("1-02 B.flac", None, None),
            track("1-01 A.flac", None, None),
            track("2-02 D.flac", None, None),
        ];
        let order = check(&tracks);
        let Order::FromNames { numbers } = &order else {
            panic!("{order:?}")
        };
        let seq: Vec<_> = numbers.iter().map(|n| (n.disc, n.track)).collect();
        assert_eq!(
            seq,
            vec![(Some(1), 1), (Some(1), 2), (Some(2), 1), (Some(2), 2)]
        );
        assert_eq!(
            numbers[2].describe(),
            "Track number from file name: 2-01 → disc 2, track 1"
        );
        assert_eq!(numbers[2].edit().disc.as_deref(), Some("2"));
        // The same numbers on two discs that are told apart by their DISCNUMBER tags.
        let tagged = vec![
            track("01 A.flac", None, Some(1)),
            track("01 B.flac", None, Some(2)),
        ];
        assert!(matches!(check(&tagged), Order::FromNames { .. }));
    }

    #[test]
    fn unclear_names_change_nothing() {
        let no_numbers = vec![
            track("Intro.flac", None, None),
            track("Song.flac", None, None),
        ];
        assert!(matches!(check(&no_numbers), Order::Unclear { .. }));
        let twice = vec![
            track("01 A.flac", None, None),
            track("01 B.flac", None, None),
        ];
        assert!(matches!(check(&twice), Order::Unclear { .. }));
        let random = vec![
            track("17 A.flac", None, None),
            track("902 B.flac", None, None),
            track("5 C.flac", None, None),
        ];
        assert!(matches!(check(&random), Order::Unclear { .. }));
        let half = vec![
            track("01 A.flac", None, None),
            track("Bonus.flac", None, None),
        ];
        assert!(matches!(check(&half), Order::Unclear { .. }));
        let mixed = vec![
            track("1-01 A.flac", None, None),
            track("02 B.flac", None, None),
        ];
        assert!(matches!(check(&mixed), Order::Unclear { .. }));
        assert!(check(&no_numbers).changes(&no_numbers).is_empty());
        assert_eq!(check(&[track("only.flac", None, None)]), Order::Fine);
    }
}
