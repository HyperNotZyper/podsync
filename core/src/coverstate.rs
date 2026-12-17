//! What PodSync remembers about covers, only on this computer (never on the iPod): which profile
//! it last wrote for an album folder, whether the user marked the cover as looking wrong on the
//! iPod, and whether PodSync changed it and is waiting for the iPod to import it.

use crate::cover::Profile;
use crate::Result;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CoverEntry {
    /// The profile PodSync last wrote for this folder.
    pub profile: Option<Profile>,
    /// The user said it looks wrong on the iPod.
    pub marked_wrong: bool,
    /// PodSync changed the cover and has not seen a Folder Sync run since.
    pub waiting: bool,
    /// PodSync changed this cover at some point (so a clean log can say "not rejected").
    pub changed: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CoverState {
    /// By album folder under /Music, such as "Manners".
    pub folders: BTreeMap<String, CoverEntry>,
}

impl CoverState {
    pub fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        crate::settings::write_json_atomic(path, self)
    }

    pub fn entry(&self, folder: &str) -> CoverEntry {
        self.folders.get(folder).cloned().unwrap_or_default()
    }

    fn edit(&mut self, folder: &str, f: impl FnOnce(&mut CoverEntry)) {
        let entry = self.folders.entry(folder.to_string()).or_default();
        f(entry);
        if *entry == CoverEntry::default() {
            self.folders.remove(folder);
        }
    }

    /// PodSync wrote a cover: remember the profile and wait for the import; the "looks wrong"
    /// mark was about the old file.
    pub fn wrote(&mut self, folder: &str, profile: Profile) {
        self.edit(folder, |e| {
            e.profile = Some(profile);
            e.waiting = true;
            e.changed = true;
            e.marked_wrong = false;
        });
    }

    pub fn mark_wrong(&mut self, folder: &str, wrong: bool) {
        self.edit(folder, |e| e.marked_wrong = wrong);
    }

    /// A cover change was undone: PodSync no longer waits for the iPod to import it.
    pub fn undone(&mut self, folder: &str) {
        self.edit(folder, |e| e.waiting = false);
    }

    /// The user pressed "I ran the import, check the log": nothing is waiting any more.
    pub fn checked(&mut self) {
        for entry in self.folders.values_mut() {
            entry.waiting = false;
        }
    }

    /// Which profile the next fix of this folder uses: A first; B when A was already written and
    /// the cover is still rejected or marked wrong.
    pub fn next_profile(&self, folder: &str, still_bad: bool) -> Profile {
        match self.entry(folder).profile {
            Some(Profile::A) if still_bad => Profile::B,
            Some(Profile::B) if still_bad => Profile::B,
            _ => Profile::A,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_a_first_then_b_when_it_is_still_bad() {
        let mut st = CoverState::default();
        assert_eq!(
            st.next_profile("Manners", true),
            Profile::A,
            "nothing written yet"
        );
        st.wrote("Manners", Profile::A);
        assert_eq!(st.next_profile("Manners", true), Profile::B);
        assert_eq!(st.next_profile("Manners", false), Profile::A);
        st.wrote("Manners", Profile::B);
        assert_eq!(st.next_profile("Manners", true), Profile::B);
    }

    #[test]
    fn waiting_ends_only_when_the_user_checks_the_log() {
        let mut st = CoverState::default();
        st.wrote("A", Profile::A);
        st.mark_wrong("A", true);
        assert!(st.entry("A").marked_wrong && st.entry("A").waiting);
        st.wrote("A", Profile::B);
        assert!(!st.entry("A").marked_wrong, "a new file is a new question");
        st.checked();
        assert!(!st.entry("A").waiting);
        assert_eq!(st.entry("A").profile, Some(Profile::B));
    }

    #[test]
    fn it_round_trips_and_a_missing_file_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("covers.json");
        assert_eq!(CoverState::load(&file), CoverState::default());
        let mut st = CoverState::default();
        st.mark_wrong("X", true);
        st.save(&file).unwrap();
        assert_eq!(CoverState::load(&file), st);
        st.mark_wrong("X", false);
        assert!(st.folders.is_empty(), "an empty entry is dropped");
    }
}
