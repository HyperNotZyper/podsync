//! PodSync core: everything that touches music files and the iPod, without
//! any GUI dependency, so a command-line front end can reuse it.
//!
//! The iPod side follows RepriseOS Folder Sync: PodSync only writes into
//! `/Music` on the iPod and never into `iPod_Control/iTunes`.

pub mod artwork;
pub mod cache;
pub mod checks;
pub mod convert;
pub mod cover;
pub mod covercheck;
pub mod coverfix;
pub mod coverstate;
pub mod device;
pub mod discover;
pub mod extensions;
pub mod fixall;
pub mod fixes;
pub mod fixplan;
pub mod folderlog;
pub mod library;
pub mod log;
pub mod lowerq;
pub mod media;
pub mod paths;
pub mod plan;
pub mod playback;
pub mod progress;
pub mod sanitize;
pub mod settings;
pub mod subject;
pub mod sync;
pub mod sysinfo;
pub mod tags;
pub mod trackorder;
pub mod udisks;

/// Errors are plain sentences: they end up in the GUI and in the sync log.
pub type Result<T> = std::result::Result<T, String>;

pub(crate) fn io_err(context: impl std::fmt::Display, error: std::io::Error) -> String {
    format!("{context}: {error}")
}
