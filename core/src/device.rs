//! Finding mounted iPods, reading their storage, mounting and ejecting them.
//!
//! Linux reads /proc/self/mountinfo and uses udisksctl; Windows looks at the drive letters and
//! ejects through the volume IOCTLs.

use crate::sysinfo;
use crate::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Mount {
    pub root: PathBuf,
    /// Block device, such as /dev/sdb2.
    pub device: String,
    pub fs_type: String,
    pub read_only: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DeviceInfo {
    pub root: PathBuf,
    pub name: String,
    pub device: Option<String>,
    /// "FAT32", "HFS+" or what the kernel reports.
    pub filesystem: String,
    pub read_only: bool,
    pub capacity: u64,
    pub free: u64,
    /// Model number from SysInfo, such as "xMB565".
    pub model: Option<String>,
    /// Product name for the model number, when it is a known iPod classic.
    pub model_name: Option<String>,
    pub serial: Option<String>,
    /// Stable across mount points: the FireWire GUID, else the volume id ("fw:…", "vol:…").
    pub id: String,
    /// Codecs the iPod lists in SysInfoExtended, as written there.
    pub audio_codecs: Vec<String>,
    /// RepriseOS extensions found in /Reprise/Extensions, lower case without dashes
    /// ("flac", "opus", "foldersync", "hireswav").
    pub extensions: Vec<String>,
    /// Whether the iPod has a /Reprise folder at all.
    pub reprise: bool,
    /// A sentence for the GUI when something limits what PodSync can do.
    pub warning: Option<String>,
}

#[cfg_attr(windows, allow(dead_code))]
/// Undoes the octal escapes in /proc/self/mountinfo (\040 for a space).
fn unescape(field: &str) -> String {
    let bytes = field.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\'
            && i + 3 < bytes.len()
            && bytes[i + 1..i + 4]
                .iter()
                .all(|c| (b'0'..=b'7').contains(c))
        {
            out.push(
                ((bytes[i + 1] - b'0') << 6) | ((bytes[i + 2] - b'0') << 3) | (bytes[i + 3] - b'0'),
            );
            i += 4;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg_attr(windows, allow(dead_code))]
/// Parses mountinfo lines: mount point, options, file system type and source.
pub fn parse_mountinfo(text: &str) -> Vec<Mount> {
    text.lines()
        .filter_map(|line| {
            let (left, right) = line.split_once(" - ")?;
            let left: Vec<&str> = left.split(' ').collect();
            let right: Vec<&str> = right.split(' ').collect();
            let root = unescape(left.get(4)?);
            let options = left.get(5)?;
            Some(Mount {
                root: PathBuf::from(root),
                fs_type: right.first()?.to_string(),
                device: unescape(right.get(1)?),
                read_only: options.split(',').any(|o| o == "ro"),
            })
        })
        .collect()
}

#[cfg(unix)]
pub fn mounts() -> Vec<Mount> {
    std::fs::read_to_string("/proc/self/mountinfo")
        .map(|t| parse_mountinfo(&t))
        .unwrap_or_default()
}

/// The drive letters of removable and fixed drives. (Network and optical drives are skipped.)
#[cfg(windows)]
pub fn mounts() -> Vec<Mount> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    // SAFETY: no arguments.
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| mask & (1 << i) != 0)
        .filter_map(|i| {
            let letter = (b'A' + i) as char;
            let root = format!("{letter}:\\");
            let wide = win::wide(&root);
            // SAFETY: `wide` is a NUL-terminated UTF-16 string.
            let kind = unsafe { GetDriveTypeW(wide.as_ptr()) };
            // 2 = removable, 3 = fixed: an iPod in disk mode shows up as either.
            if kind != 2 && kind != 3 {
                return None;
            }
            let (fs_type, _serial, read_only) = win::volume_info(&wide);
            Some(Mount {
                root: PathBuf::from(root),
                device: format!("{letter}:"),
                fs_type,
                read_only,
            })
        })
        .collect()
}

/// Whether a folder looks like the root of an iPod.
pub fn is_ipod_root(root: &Path) -> bool {
    root.join("iPod_Control").is_dir()
}

/// Every mounted volume with an iPod_Control folder.
pub fn find_ipods() -> Vec<Mount> {
    mounts()
        .into_iter()
        .filter(|m| m.root.parent().is_some() || cfg!(windows))
        .filter(|m| m.root != Path::new("/") && is_ipod_root(&m.root))
        .collect()
}

fn filesystem_name(fs_type: &str) -> String {
    match fs_type.to_ascii_lowercase().as_str() {
        "vfat" | "msdos" | "fat" | "fat32" => "FAT32".into(),
        "hfsplus" | "hfs" | "hfs+" => "HFS+".into(),
        "exfat" => "exFAT".into(),
        "" => "Unknown".into(),
        _ => fs_type.to_string(),
    }
}

/// (capacity, free) in bytes.
#[cfg(unix)]
pub fn space(root: &Path) -> Result<(u64, u64)> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let path = CString::new(root.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: `path` is a valid C string and `stat` a writable statvfs.
    if unsafe { libc::statvfs(path.as_ptr(), &mut stat) } != 0 {
        return Err(format!(
            "Cannot read free space of {}: {}",
            root.display(),
            std::io::Error::last_os_error()
        ));
    }
    let block = stat.f_frsize as u64;
    Ok((stat.f_blocks as u64 * block, stat.f_bavail as u64 * block))
}

#[cfg(windows)]
pub fn space(root: &Path) -> Result<(u64, u64)> {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let wide = win::wide(&root.to_string_lossy());
    let (mut free, mut total, mut total_free) = (0u64, 0u64, 0u64);
    // SAFETY: `wide` is NUL-terminated and the three outputs are writable u64s.
    if unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free, &mut total, &mut total_free) } == 0 {
        return Err(format!(
            "Cannot read free space of {}: {}",
            root.display(),
            std::io::Error::last_os_error()
        ));
    }
    Ok((total, free))
}

/// Information about one iPod. `mount` comes from mountinfo when known; a
/// folder chosen by hand (or a test folder) works without it.
pub fn inspect(root: &Path, mount: Option<&Mount>) -> Result<DeviceInfo> {
    if !is_ipod_root(root) {
        return Err(format!(
            "{} has no iPod_Control folder, so it is not an iPod.",
            root.display()
        ));
    }
    let (capacity, free) = space(root)?;
    let fs_type = mount.map(|m| m.fs_type.as_str()).unwrap_or("");
    let filesystem = filesystem_name(fs_type);
    let read_only = mount.is_some_and(|m| m.read_only);
    let warning = if filesystem == "HFS+" {
        Some(if read_only {
            "This iPod uses HFS+ and Linux mounted it read-only. PodSync cannot write to it; restore it as a Windows-formatted (FAT32) iPod.".into()
        } else {
            "This iPod uses HFS+. Linux often writes HFS+ unreliably; a FAT32 (Windows-formatted) iPod is safer.".into()
        })
    } else if read_only {
        Some("The iPod is mounted read-only. PodSync can only show what is on it.".into())
    } else {
        None
    };
    let sys = sysinfo::read(root);
    let id = match (&sys.guid, mount.and_then(volume_id)) {
        (Some(guid), _) => format!("fw:{guid}"),
        (None, Some(volume)) => format!("vol:{volume}"),
        (None, None) => format!("path:{}", root.display()),
    };
    let name = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "iPod".into());
    Ok(DeviceInfo {
        root: root.to_path_buf(),
        name,
        device: mount.map(|m| m.device.clone()),
        filesystem,
        read_only,
        capacity,
        free,
        model: sys.model_number.clone(),
        model_name: sys
            .model_number
            .as_deref()
            .and_then(sysinfo::model_name)
            .map(str::to_string),
        serial: sys.serial.clone(),
        id,
        audio_codecs: sys.audio_codecs.clone(),
        extensions: crate::checks::installed_extensions(root)
            .into_iter()
            .collect(),
        reprise: root.join("Reprise").is_dir(),
        warning,
    })
}

/// Information for every mounted iPod.
pub fn detect() -> Vec<DeviceInfo> {
    find_ipods()
        .iter()
        .filter_map(|m| inspect(&m.root, Some(m)).ok())
        .collect()
}

/// Information for a folder, with the mount details when it is a mount point.
pub fn inspect_path(root: &Path) -> Result<DeviceInfo> {
    let all = mounts();
    let mount = all.iter().find(|m| m.root == root);
    inspect(root, mount)
}

/// A stable id for the volume: the file system UUID on Linux, the serial number on Windows.
#[cfg(unix)]
fn volume_id(mount: &Mount) -> Option<String> {
    let device = std::fs::canonicalize(&mount.device).ok()?;
    std::fs::read_dir("/dev/disk/by-uuid")
        .ok()?
        .flatten()
        .find(|e| std::fs::canonicalize(e.path()).is_ok_and(|target| target == device))
        .map(|e| e.file_name().to_string_lossy().to_uppercase())
}

#[cfg(windows)]
fn volume_id(mount: &Mount) -> Option<String> {
    let (_, serial, _) = win::volume_info(&win::wide(&mount.root.to_string_lossy()));
    serial.map(|s| format!("{:04X}-{:04X}", s >> 16, s & 0xFFFF))
}

#[cfg(unix)]
fn udisksctl(args: &[&str]) -> Result<String> {
    let output = std::process::Command::new("udisksctl")
        .args(args)
        .arg("--no-user-interaction")
        .output()
        .map_err(|e| format!("Could not run udisksctl (is udisks2 installed?): {e}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        Err(format!(
            "udisksctl {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

/// Unmounts the iPod and powers it off, after which Folder Sync imports.
#[cfg(unix)]
pub fn eject(root: &Path) -> Result<()> {
    let all = mounts();
    let mount = all
        .iter()
        .find(|m| m.root == root)
        .ok_or("The iPod is not mounted any more.")?;
    if !mount.device.starts_with("/dev/") {
        return Err(format!("Unexpected device {} for the iPod.", mount.device));
    }
    // SAFETY: sync(2) has no preconditions.
    unsafe { libc::sync() };
    udisksctl(&["unmount", "-b", &mount.device]).map_err(|e| {
        format!("Could not unmount the iPod. Close files and windows using it and try again. ({e})")
    })?;
    // Power-off accepts the partition and powers off its drive.
    udisksctl(&["power-off", "-b", &mount.device])
        .map(|_| ())
        .map_err(|e| {
            format!(
                "The iPod is unmounted, but powering it off failed; you can unplug it now. ({e})"
            )
        })
}

/// Locks, dismounts and ejects the volume, which is what "Safely Remove Hardware" does.
#[cfg(windows)]
pub fn eject(root: &Path) -> Result<()> {
    win::eject(root)
}

/// An iPod that is plugged in but not mounted, as udisks sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unmounted {
    /// The partition, such as /dev/sdb2.
    pub device: String,
    pub fs_type: String,
}

/// Parses `lsblk -P` lines (KEY="value" pairs) into the partitions of Apple disks that have a
/// file system and no mount point. Only disks whose vendor or model says Apple or iPod count, so
/// a USB stick is never mounted by accident.
#[cfg(unix)]
pub fn parse_unmounted(text: &str) -> Vec<Unmounted> {
    fn fields(line: &str) -> std::collections::HashMap<String, String> {
        let mut map = std::collections::HashMap::new();
        let mut rest = line;
        while let Some((key, after)) = rest.split_once("=\"") {
            let Some((value, tail)) = after.split_once('"') else {
                break;
            };
            map.insert(key.trim().to_string(), value.to_string());
            rest = tail;
        }
        map
    }
    let rows: Vec<_> = text.lines().map(fields).collect();
    let is_apple = |r: &std::collections::HashMap<String, String>| {
        let both = format!(
            "{} {}",
            r.get("VENDOR").map_or("", |v| v),
            r.get("MODEL").map_or("", |v| v)
        )
        .to_lowercase();
        both.contains("apple") || both.contains("ipod")
    };
    let apple_disks: Vec<&str> = rows
        .iter()
        .filter(|r| r.get("TYPE").is_some_and(|t| t == "disk") && is_apple(r))
        .filter_map(|r| r.get("KNAME").map(String::as_str))
        .collect();
    rows.iter()
        .filter(|r| {
            let fs = r.get("FSTYPE").map_or("", |v| v);
            matches!(fs, "vfat" | "hfsplus" | "hfs" | "exfat")
                && r.get("MOUNTPOINTS").is_none_or(|m| m.trim().is_empty())
                && r.get("PKNAME")
                    .is_some_and(|p| apple_disks.contains(&p.as_str()))
        })
        .filter_map(|r| {
            Some(Unmounted {
                device: r.get("PATH")?.clone(),
                fs_type: r.get("FSTYPE")?.clone(),
            })
        })
        .collect()
}

/// iPods that are connected but not mounted. Asks `lsblk`, so call it when the list of block
/// devices changed, not in a tight loop.
#[cfg(unix)]
pub fn unmounted_ipods() -> Vec<Unmounted> {
    std::process::Command::new("lsblk")
        .args([
            "-P",
            "-o",
            "KNAME,PKNAME,PATH,TYPE,VENDOR,MODEL,FSTYPE,MOUNTPOINTS",
        ])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| parse_unmounted(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_default()
}

/// Mounts a partition with udisks, as a desktop would, and returns where it is mounted.
#[cfg(unix)]
pub fn mount(device: &str) -> Result<PathBuf> {
    let out = udisksctl(&["mount", "-b", device])
        .map_err(|e| format!("Could not mount the iPod ({device}). Open it in your file manager, or mount it yourself and press Refresh. ({e})"))?;
    // "Mounted /dev/sdb2 at /run/media/user/IPOD."
    out.rsplit_once(" at ")
        .map(|(_, p)| PathBuf::from(p.trim().trim_end_matches('.')))
        .ok_or_else(|| format!("udisksctl mounted {device} but did not say where: {out}"))
}

/// A string that changes when drives appear or disappear, so callers can skip the expensive checks.
#[cfg(unix)]
pub fn block_device_stamp() -> String {
    std::fs::read_to_string("/proc/partitions").unwrap_or_default()
}

#[cfg(windows)]
pub fn block_device_stamp() -> String {
    mounts()
        .iter()
        .map(|m| m.device.clone())
        .collect::<Vec<_>>()
        .join(",")
}

/// Windows has no udisks: drives mount themselves.
#[cfg(windows)]
pub fn unmounted_ipods() -> Vec<Unmounted> {
    Vec::new()
}

#[cfg(windows)]
pub fn mount(device: &str) -> Result<PathBuf> {
    Err(format!(
        "Windows mounts {device} by itself; it is not available yet."
    ))
}

#[cfg(windows)]
mod win {
    use super::{Path, Result};
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::{
        CloseHandle, GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FlushFileBuffers, GetVolumeInformationW, FILE_SHARE_READ, FILE_SHARE_WRITE,
        OPEN_EXISTING,
    };
    use windows_sys::Win32::System::Ioctl::{
        FSCTL_DISMOUNT_VOLUME, FSCTL_LOCK_VOLUME, IOCTL_STORAGE_EJECT_MEDIA,
        IOCTL_STORAGE_MEDIA_REMOVAL, PREVENT_MEDIA_REMOVAL,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;

    /// NUL-terminated UTF-16.
    pub fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn from_wide(buffer: &[u16]) -> String {
        let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        String::from_utf16_lossy(&buffer[..end])
    }

    /// (file system name, serial number, read-only) of the volume at a drive root such as `E:\`.
    pub fn volume_info(root: &[u16]) -> (String, Option<u32>, bool) {
        let mut name = [0u16; 64];
        let (mut serial, mut max_component, mut flags) = (0u32, 0u32, 0u32);
        // SAFETY: `root` is NUL-terminated; the output pointers are valid for their sizes.
        let ok = unsafe {
            GetVolumeInformationW(
                root.as_ptr(),
                null_mut(),
                0,
                &mut serial,
                &mut max_component,
                &mut flags,
                name.as_mut_ptr(),
                name.len() as u32,
            )
        };
        if ok == 0 {
            return (String::new(), None, false);
        }
        // FILE_READ_ONLY_VOLUME
        (from_wide(&name), Some(serial), flags & 0x0008_0000 != 0)
    }

    fn control(
        handle: windows_sys::Win32::Foundation::HANDLE,
        code: u32,
        input: Option<&PREVENT_MEDIA_REMOVAL>,
    ) -> bool {
        let mut returned = 0u32;
        let (ptr, len) = match input {
            Some(i) => (
                i as *const _ as *const core::ffi::c_void,
                std::mem::size_of::<PREVENT_MEDIA_REMOVAL>() as u32,
            ),
            None => (null(), 0),
        };
        // SAFETY: `handle` is an open volume handle; the input (if any) outlives the call.
        unsafe {
            DeviceIoControl(
                handle,
                code,
                ptr,
                len,
                null_mut(),
                0,
                &mut returned,
                null_mut(),
            ) != 0
        }
    }

    pub fn eject(root: &Path) -> Result<()> {
        let letter = root
            .to_string_lossy()
            .chars()
            .next()
            .filter(|c| c.is_ascii_alphabetic())
            .ok_or("The iPod has no drive letter.")?
            .to_ascii_uppercase();
        let path = wide(&format!(r"\\.\{letter}:"));
        // SAFETY: `path` is NUL-terminated; no security attributes or template are used.
        let handle = unsafe {
            CreateFileW(
                path.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null(),
                OPEN_EXISTING,
                0,
                null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(format!(
                "Could not open drive {letter}: to eject it ({}).",
                std::io::Error::last_os_error()
            ));
        }
        // SAFETY: `handle` is open.
        unsafe { FlushFileBuffers(handle) };
        let result = (|| {
            if !control(handle, FSCTL_LOCK_VOLUME, None) {
                return Err(format!(
                    "Could not eject the iPod: something is still using drive {letter}:. Close windows and programs that use it and try again."
                ));
            }
            if !control(handle, FSCTL_DISMOUNT_VOLUME, None) {
                return Err(format!("Windows would not dismount drive {letter}:."));
            }
            let allow = PREVENT_MEDIA_REMOVAL {
                PreventMediaRemoval: false,
            };
            control(handle, IOCTL_STORAGE_MEDIA_REMOVAL, Some(&allow));
            if !control(handle, IOCTL_STORAGE_EJECT_MEDIA, None) {
                return Err(format!(
                    "The iPod is dismounted, but Windows did not eject it; you can unplug it now ({}).",
                    std::io::Error::last_os_error()
                ));
            }
            Ok(())
        })();
        // SAFETY: `handle` is open and not used after this.
        unsafe { CloseHandle(handle) };
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mountinfo_with_spaces() {
        let text = "36 25 8:2 / / rw,relatime shared:1 - btrfs /dev/nvme0n1p2 rw\n\
                    120 36 8:18 / /run/media/user/MY\\040IPOD rw,nosuid,nodev,relatime shared:70 - vfat /dev/sdb2 rw,uid=1000\n\
                    121 36 8:19 / /run/media/user/Mac ro,relatime - hfsplus /dev/sdc2 ro\n";
        let mounts = parse_mountinfo(text);
        assert_eq!(mounts.len(), 3);
        assert_eq!(mounts[1].root, PathBuf::from("/run/media/user/MY IPOD"));
        assert_eq!(mounts[1].device, "/dev/sdb2");
        assert_eq!(mounts[1].fs_type, "vfat");
        assert!(!mounts[1].read_only);
        assert!(mounts[2].read_only);
    }

    #[test]
    fn hfs_plus_gets_a_warning() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("iPod_Control")).unwrap();
        let mount = Mount {
            root: dir.path().into(),
            device: "/dev/sdz2".into(),
            fs_type: "hfsplus".into(),
            read_only: true,
        };
        let info = inspect(dir.path(), Some(&mount)).unwrap();
        assert_eq!(info.filesystem, "HFS+");
        assert!(info.warning.unwrap().contains("read-only"));
        assert!(info.capacity > 0);
    }

    #[test]
    fn plain_folders_are_not_ipods() {
        let dir = tempfile::tempdir().unwrap();
        assert!(inspect(dir.path(), None).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn finds_unmounted_ipod_partitions_only() {
        let text = concat!(
            "KNAME=\"sdb\" PKNAME=\"\" PATH=\"/dev/sdb\" TYPE=\"disk\" VENDOR=\"Apple   \" MODEL=\"iPod\" FSTYPE=\"\" MOUNTPOINTS=\"\"\n",
            "KNAME=\"sdb1\" PKNAME=\"sdb\" PATH=\"/dev/sdb1\" TYPE=\"part\" VENDOR=\"\" MODEL=\"\" FSTYPE=\"\" MOUNTPOINTS=\"\"\n",
            "KNAME=\"sdb2\" PKNAME=\"sdb\" PATH=\"/dev/sdb2\" TYPE=\"part\" VENDOR=\"\" MODEL=\"\" FSTYPE=\"vfat\" MOUNTPOINTS=\"\"\n",
            "KNAME=\"sdc\" PKNAME=\"\" PATH=\"/dev/sdc\" TYPE=\"disk\" VENDOR=\"SanDisk\" MODEL=\"Cruzer\" FSTYPE=\"\" MOUNTPOINTS=\"\"\n",
            "KNAME=\"sdc1\" PKNAME=\"sdc\" PATH=\"/dev/sdc1\" TYPE=\"part\" VENDOR=\"\" MODEL=\"\" FSTYPE=\"vfat\" MOUNTPOINTS=\"\"\n",
            "KNAME=\"sdd\" PKNAME=\"\" PATH=\"/dev/sdd\" TYPE=\"disk\" VENDOR=\"Apple\" MODEL=\"iPod\" FSTYPE=\"\" MOUNTPOINTS=\"\"\n",
            "KNAME=\"sdd2\" PKNAME=\"sdd\" PATH=\"/dev/sdd2\" TYPE=\"part\" VENDOR=\"\" MODEL=\"\" FSTYPE=\"vfat\" MOUNTPOINTS=\"/run/media/user/IPOD\"\n",
        );
        assert_eq!(
            parse_unmounted(text),
            vec![Unmounted {
                device: "/dev/sdb2".into(),
                fs_type: "vfat".into()
            }]
        );
    }
}
