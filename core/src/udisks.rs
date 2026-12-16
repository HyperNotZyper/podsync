//! Mounting and ejecting an iPod through UDisks2, without any program running as root.
//!
//! This module holds the decisions and a trait for the D-Bus calls, so everything can be tested
//! with a mock. The real implementation (Linux only) lives in the app, on the system bus.
//!
//! Rules: only a USB drive whose Vendor is "Apple" and whose Model starts with "iPod" is ever
//! touched, and only when its data partition is clear (exactly one FAT32 partition). Anything
//! doubtful is left alone. Unmounting never forces or goes lazy; a busy iPod is reported and
//! nothing else happens. PodSync never uses sudo or pkexec, and never runs fsck or formats.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Said after a successful eject.
pub const EJECTED_NOTE: &str = "The iPod may now import your changes (RepriseOS Folder Sync). Wait until it shows its normal menu before unplugging.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriveInfo {
    /// The D-Bus object path of the drive.
    pub id: String,
    pub vendor: String,
    pub model: String,
    /// "usb", "ieee1394", …
    pub bus: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockInfo {
    /// The D-Bus object path of the block device.
    pub id: String,
    /// The drive it belongs to.
    pub drive: String,
    /// "/dev/sdb2"
    pub device: String,
    /// "vfat", "hfsplus", …; empty when there is no file system.
    pub fs_type: String,
    pub mount_points: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UdisksError {
    /// Something has the iPod open.
    Busy(String),
    /// polkit did not allow it.
    NotAuthorized(String),
    /// UDisks2 or the system bus is not there.
    Unavailable(String),
    Other(String),
}

impl UdisksError {
    /// A sentence for the user.
    pub fn message(&self) -> String {
        match self {
            UdisksError::Busy(d) => format!(
                "The iPod is busy: something is still using it ({d}). Close files and windows that use it and try again. PodSync did not force anything."
            ),
            UdisksError::NotAuthorized(d) => format!(
                "Your system did not allow this (polkit: {d}). PodSync never asks for administrator rights; mount or eject the iPod with your file manager instead."
            ),
            UdisksError::Unavailable(d) => format!(
                "udisks2 is not available ({d}). Install and start udisks2 to mount and eject the iPod from PodSync."
            ),
            UdisksError::Other(d) => d.clone(),
        }
    }
}

/// The UDisks2 calls PodSync uses. Nothing here can force, format or repair.
pub trait Udisks {
    /// Whether UDisks2 answers on the system bus.
    fn available(&self) -> bool;
    fn drives(&self) -> Result<Vec<DriveInfo>, UdisksError>;
    fn blocks(&self) -> Result<Vec<BlockInfo>, UdisksError>;
    /// Mounts the block device; returns where.
    fn mount(&self, block: &str) -> Result<PathBuf, UdisksError>;
    /// Unmounts without force.
    fn unmount(&self, block: &str) -> Result<(), UdisksError>;
    /// Ejects the drive.
    fn eject(&self, drive: &str) -> Result<(), UdisksError>;
}

/// Whether a drive is an iPod: USB, Vendor "Apple", Model starting with "iPod".
pub fn is_ipod(drive: &DriveInfo) -> bool {
    drive.bus.eq_ignore_ascii_case("usb")
        && drive.vendor.trim().eq_ignore_ascii_case("apple")
        && drive.model.trim().starts_with("iPod")
}

/// An iPod that UDisks2 sees.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundIpod {
    pub drive: String,
    pub model: String,
    /// The data partition's block device, such as /dev/sdb2; `None` when it is not clear which.
    pub device: Option<String>,
    /// Where it is mounted, when it is.
    pub mounted_at: Option<PathBuf>,
    #[serde(skip)]
    pub block: Option<String>,
}

impl FoundIpod {
    /// Found, clear and not mounted: the Device screen offers Mount.
    pub fn can_mount(&self) -> bool {
        self.block.is_some() && self.mounted_at.is_none()
    }
}

/// The iPods on the system bus with their data partition. A drive whose data partition is not
/// exactly one FAT32 partition gets `device: None`, and is never mounted.
pub fn find_ipods(ud: &dyn Udisks) -> Result<Vec<FoundIpod>, UdisksError> {
    let drives: Vec<DriveInfo> = ud.drives()?.into_iter().filter(is_ipod).collect();
    if drives.is_empty() {
        return Ok(Vec::new());
    }
    let blocks = ud.blocks()?;
    Ok(drives
        .into_iter()
        .map(|d| {
            let data: Vec<&BlockInfo> = blocks
                .iter()
                .filter(|b| b.drive == d.id && b.fs_type == "vfat")
                .collect();
            let chosen = (data.len() == 1).then(|| data[0]);
            FoundIpod {
                model: d.model.trim().to_string(),
                device: chosen.map(|b| b.device.clone()),
                mounted_at: chosen.and_then(|b| b.mount_points.first().cloned()),
                block: chosen.map(|b| b.id.clone()),
                drive: d.id,
            }
        })
        .collect())
}

/// Mounts an iPod that [`find_ipods`] found. Does nothing when it is already mounted or unclear.
pub fn mount_ipod(ud: &dyn Udisks, ipod: &FoundIpod) -> Result<Option<PathBuf>, UdisksError> {
    if let Some(at) = &ipod.mounted_at {
        return Ok(Some(at.clone()));
    }
    // Look again: only mount what is still an iPod's data partition.
    let again = find_ipods(ud)?;
    let Some(current) = again.iter().find(|f| f.drive == ipod.drive) else {
        return Ok(None);
    };
    match (&current.block, &current.mounted_at) {
        (_, Some(at)) => Ok(Some(at.clone())),
        (Some(block), None) => ud.mount(block).map(Some),
        (None, None) => Ok(None),
    }
}

/// Unmounts every mounted partition of the iPod, then ejects the drive. Stops at the first
/// problem: a busy iPod is reported and nothing is ejected.
pub fn eject_ipod(ud: &dyn Udisks, drive: &str) -> Result<(), UdisksError> {
    let drives = ud.drives()?;
    let Some(found) = drives.iter().find(|d| d.id == drive) else {
        return Err(UdisksError::Other(
            "The iPod is not connected any more.".into(),
        ));
    };
    if !is_ipod(found) {
        return Err(UdisksError::Other(
            "That drive is not an iPod; PodSync leaves it alone.".into(),
        ));
    }
    for block in ud
        .blocks()?
        .iter()
        .filter(|b| b.drive == drive && !b.mount_points.is_empty())
    {
        ud.unmount(&block.id)?;
    }
    ud.eject(drive)
}

/// The drive of the iPod mounted at `root`, if it is one.
pub fn drive_of_mount(
    ud: &dyn Udisks,
    root: &std::path::Path,
) -> Result<Option<String>, UdisksError> {
    Ok(find_ipods(ud)?
        .into_iter()
        .find(|f| f.mounted_at.as_deref() == Some(root))
        .map(|f| f.drive))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A UDisks2 that records what it was asked to do.
    pub struct Mock {
        pub drives: Vec<DriveInfo>,
        pub blocks: RefCell<Vec<BlockInfo>>,
        pub calls: RefCell<Vec<String>>,
        pub busy: bool,
        pub denied: bool,
        pub up: bool,
    }

    impl Mock {
        fn new(drives: Vec<DriveInfo>, blocks: Vec<BlockInfo>) -> Self {
            Mock {
                drives,
                blocks: RefCell::new(blocks),
                calls: RefCell::new(vec![]),
                busy: false,
                denied: false,
                up: true,
            }
        }
    }

    impl Udisks for Mock {
        fn available(&self) -> bool {
            self.up
        }
        fn drives(&self) -> Result<Vec<DriveInfo>, UdisksError> {
            if !self.up {
                return Err(UdisksError::Unavailable("no bus".into()));
            }
            Ok(self.drives.clone())
        }
        fn blocks(&self) -> Result<Vec<BlockInfo>, UdisksError> {
            Ok(self.blocks.borrow().clone())
        }
        fn mount(&self, block: &str) -> Result<PathBuf, UdisksError> {
            self.calls.borrow_mut().push(format!("mount {block}"));
            if self.denied {
                return Err(UdisksError::NotAuthorized("not allowed".into()));
            }
            let at = PathBuf::from("/run/media/me/IPOD");
            for b in self
                .blocks
                .borrow_mut()
                .iter_mut()
                .filter(|b| b.id == block)
            {
                b.mount_points = vec![at.clone()];
            }
            Ok(at)
        }
        fn unmount(&self, block: &str) -> Result<(), UdisksError> {
            self.calls.borrow_mut().push(format!("unmount {block}"));
            if self.busy {
                return Err(UdisksError::Busy("target is busy".into()));
            }
            Ok(())
        }
        fn eject(&self, drive: &str) -> Result<(), UdisksError> {
            self.calls.borrow_mut().push(format!("eject {drive}"));
            Ok(())
        }
    }

    fn drive(id: &str, vendor: &str, model: &str, bus: &str) -> DriveInfo {
        DriveInfo {
            id: id.into(),
            vendor: vendor.into(),
            model: model.into(),
            bus: bus.into(),
        }
    }

    fn block(id: &str, drive: &str, fs: &str, mounted: Option<&str>) -> BlockInfo {
        BlockInfo {
            id: id.into(),
            drive: drive.into(),
            device: format!("/dev/{id}"),
            fs_type: fs.into(),
            mount_points: mounted.map(PathBuf::from).into_iter().collect(),
        }
    }

    fn ipod_mock() -> Mock {
        Mock::new(
            vec![
                drive("d1", "Apple", "iPod", "usb"),
                drive("d2", "SanDisk", "Ultra", "usb"),
            ],
            vec![
                block("sdb1", "d1", "", None),
                block("sdb2", "d1", "vfat", None),
                block("sdc1", "d2", "vfat", None),
            ],
        )
    }

    #[test]
    fn only_a_usb_apple_ipod_counts() {
        assert!(is_ipod(&drive("a", "Apple", "iPod", "usb")));
        assert!(is_ipod(&drive("a", "Apple ", "iPod Classic", "usb")));
        assert!(
            !is_ipod(&drive("a", "Apple", "SuperDrive", "usb")),
            "other Apple hardware"
        );
        assert!(
            !is_ipod(&drive("a", "Generic", "iPod", "usb")),
            "wrong vendor"
        );
        assert!(!is_ipod(&drive("a", "Apple", "iPod", "sata")), "not USB");
        assert!(
            !is_ipod(&drive("a", "Apple", "my iPod", "usb")),
            "the model must start with iPod"
        );
    }

    #[test]
    fn finds_the_data_partition_and_ignores_other_drives() {
        let found = find_ipods(&ipod_mock()).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].device.as_deref(), Some("/dev/sdb2"));
        assert!(found[0].can_mount());
    }

    #[test]
    fn two_fat_partitions_are_doubtful_so_nothing_is_offered() {
        let mock = Mock::new(
            vec![drive("d1", "Apple", "iPod", "usb")],
            vec![
                block("sdb1", "d1", "vfat", None),
                block("sdb2", "d1", "vfat", None),
            ],
        );
        let found = find_ipods(&mock).unwrap();
        assert_eq!(found[0].device, None);
        assert!(!found[0].can_mount());
        assert_eq!(mount_ipod(&mock, &found[0]).unwrap(), None);
        assert!(mock.calls.borrow().is_empty(), "nothing was touched");
    }

    #[test]
    fn mounting_touches_only_the_ipods_data_partition() {
        let mock = ipod_mock();
        let found = find_ipods(&mock).unwrap();
        let at = mount_ipod(&mock, &found[0]).unwrap();
        assert_eq!(at, Some(PathBuf::from("/run/media/me/IPOD")));
        assert_eq!(*mock.calls.borrow(), vec!["mount sdb2"]);
        // Already mounted: no second call.
        let again = find_ipods(&mock).unwrap();
        assert_eq!(
            again[0].mounted_at.as_deref(),
            Some(std::path::Path::new("/run/media/me/IPOD"))
        );
        mount_ipod(&mock, &again[0]).unwrap();
        assert_eq!(mock.calls.borrow().len(), 1);
    }

    #[test]
    fn a_refusal_from_polkit_is_a_clear_message() {
        let mut mock = ipod_mock();
        mock.denied = true;
        let found = find_ipods(&mock).unwrap();
        let err = mount_ipod(&mock, &found[0]).unwrap_err();
        assert!(matches!(err, UdisksError::NotAuthorized(_)));
        let text = err.message();
        assert!(
            text.contains("polkit") && text.contains("never asks for administrator rights"),
            "{text}"
        );
    }

    #[test]
    fn ejecting_unmounts_then_ejects_without_force() {
        let mock = Mock::new(
            vec![drive("d1", "Apple", "iPod", "usb")],
            vec![
                block("sdb1", "d1", "", None),
                block("sdb2", "d1", "vfat", Some("/run/media/me/IPOD")),
            ],
        );
        eject_ipod(&mock, "d1").unwrap();
        assert_eq!(*mock.calls.borrow(), vec!["unmount sdb2", "eject d1"]);
        assert!(EJECTED_NOTE.contains("Wait until it shows its normal menu"));
    }

    #[test]
    fn a_busy_ipod_is_reported_and_not_ejected() {
        let mut mock = Mock::new(
            vec![drive("d1", "Apple", "iPod", "usb")],
            vec![block("sdb2", "d1", "vfat", Some("/m"))],
        );
        mock.busy = true;
        let err = eject_ipod(&mock, "d1").unwrap_err();
        assert!(matches!(err, UdisksError::Busy(_)));
        assert!(err.message().contains("did not force anything"));
        assert_eq!(
            *mock.calls.borrow(),
            vec!["unmount sdb2"],
            "no eject after a busy unmount"
        );
    }

    #[test]
    fn another_drive_is_never_ejected() {
        let mock = ipod_mock();
        let err = eject_ipod(&mock, "d2").unwrap_err();
        assert!(err.message().contains("not an iPod"));
        assert!(mock.calls.borrow().is_empty());
    }

    #[test]
    fn without_udisks_everything_says_so() {
        let mut mock = ipod_mock();
        mock.up = false;
        assert!(!mock.available());
        let err = find_ipods(&mock).unwrap_err();
        assert!(matches!(err, UdisksError::Unavailable(_)));
        assert!(err.message().contains("Install and start udisks2"));
    }
}
