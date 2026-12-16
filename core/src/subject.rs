//! What an action is about, in words: the song title when it touches exactly one song, the album
//! when it touches several songs of one album, and "N albums" for several albums. One place so
//! progress, confirmations, summaries, the Sync Log and the Undo list all say the same thing.

use crate::media::TrackInfo;
use std::collections::BTreeSet;

/// One song an action touches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Subject {
    pub album: String,
    pub title: Option<String>,
    pub file_name: String,
}

impl Subject {
    pub fn of(track: &TrackInfo, album_title: &str) -> Self {
        Subject {
            album: album_title.to_string(),
            title: track.title.clone(),
            file_name: track.file_name.clone(),
        }
    }

    /// The title, or the file name without its extension when the title is missing.
    pub fn name(&self) -> String {
        match self.title.as_deref().map(str::trim) {
            Some(t) if !t.is_empty() => t.to_string(),
            _ => match self.file_name.rsplit_once('.') {
                Some((stem, _)) if !stem.is_empty() => stem.to_string(),
                _ => self.file_name.clone(),
            },
        }
    }
}

/// "Basket Case" for one song, the album for several songs of one album, "3 albums" otherwise.
pub fn subject_label(items: &[Subject]) -> String {
    match items {
        [] => String::new(),
        [one] => one.name(),
        many => {
            let albums: BTreeSet<&str> = many.iter().map(|s| s.album.as_str()).collect();
            if albums.len() == 1 {
                many[0].album.clone()
            } else {
                format!("{} albums", albums.len())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(album: &str, title: Option<&str>, file: &str) -> Subject {
        Subject {
            album: album.into(),
            title: title.map(Into::into),
            file_name: file.into(),
        }
    }

    #[test]
    fn one_song_shows_its_title() {
        assert_eq!(
            subject_label(&[s("Dookie", Some("Basket Case"), "07 Basket Case.flac")]),
            "Basket Case"
        );
    }

    #[test]
    fn a_missing_title_falls_back_to_the_file_name_without_extension() {
        assert_eq!(
            subject_label(&[s("Dookie", None, "07 Basket Case.flac")]),
            "07 Basket Case"
        );
        assert_eq!(
            subject_label(&[s("Dookie", Some("  "), "track.one.flac")]),
            "track.one"
        );
    }

    #[test]
    fn several_songs_of_one_album_show_the_album() {
        assert_eq!(
            subject_label(&[
                s("Dookie", Some("A"), "a.flac"),
                s("Dookie", Some("B"), "b.flac")
            ]),
            "Dookie"
        );
    }

    #[test]
    fn several_albums_show_a_count() {
        let items = [
            s("Dookie", Some("A"), "a"),
            s("Dookie", Some("B"), "b"),
            s("Insomniac", Some("C"), "c"),
        ];
        assert_eq!(subject_label(&items), "2 albums");
    }
}
