//! UDisks2 on the system bus (Linux only): the real implementation of
//! [`podsync_core::udisks::Udisks`]. It only calls `GetManagedObjects` (read), `Filesystem.Mount`,
//! `Filesystem.Unmount` (without force) and `Drive.Eject`. There is no sudo, no pkexec, no fsck.
//! Every call sets `auth.no_user_interaction`, so a polkit refusal comes back as an error to show.

use podsync_core::udisks::{BlockInfo, DriveInfo, Udisks, UdisksError};
use std::collections::HashMap;
use std::path::PathBuf;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

const SERVICE: &str = "org.freedesktop.UDisks2";
const ROOT: &str = "/org/freedesktop/UDisks2";

type Properties = HashMap<String, OwnedValue>;
type Objects = HashMap<OwnedObjectPath, HashMap<String, Properties>>;

pub struct ZbusUdisks;

fn convert(error: zbus::Error) -> UdisksError {
    if let zbus::Error::MethodError(name, description, _) = &error {
        let detail = description.clone().unwrap_or_else(|| name.to_string());
        let name = name.as_str();
        if name.ends_with("Error.DeviceBusy") {
            return UdisksError::Busy(detail);
        }
        if name.contains("NotAuthorized") {
            return UdisksError::NotAuthorized(detail);
        }
        if name.ends_with("Error.ServiceUnknown") || name.contains("NameHasNoOwner") {
            return UdisksError::Unavailable(detail);
        }
        return UdisksError::Other(detail);
    }
    UdisksError::Unavailable(error.to_string())
}

fn string(props: &Properties, key: &str) -> String {
    props
        .get(key)
        .and_then(|v| String::try_from(v.clone()).ok())
        .unwrap_or_default()
}

/// A NUL-terminated byte string (`ay`), as UDisks2 sends paths.
fn bytes(value: &OwnedValue) -> Option<String> {
    let raw = Vec::<u8>::try_from(value.clone()).ok()?;
    Some(String::from_utf8_lossy(raw.split(|b| *b == 0).next().unwrap_or(&[])).into_owned())
}

fn objects() -> Result<Objects, UdisksError> {
    let connection = Connection::system().map_err(convert)?;
    let proxy = Proxy::new(
        &connection,
        SERVICE,
        ROOT,
        "org.freedesktop.DBus.ObjectManager",
    )
    .map_err(convert)?;
    proxy.call("GetManagedObjects", &()).map_err(convert)
}

fn options() -> HashMap<&'static str, Value<'static>> {
    HashMap::from([("auth.no_user_interaction", Value::from(true))])
}

fn call_on(path: &str, interface: &str, method: &str) -> Result<(), UdisksError> {
    let connection = Connection::system().map_err(convert)?;
    let proxy = Proxy::new(
        &connection,
        SERVICE,
        path.to_string(),
        interface.to_string(),
    )
    .map_err(convert)?;
    proxy
        .call::<_, _, ()>(method, &(options(),))
        .map_err(convert)
}

impl Udisks for ZbusUdisks {
    fn available(&self) -> bool {
        objects().is_ok()
    }

    fn drives(&self) -> Result<Vec<DriveInfo>, UdisksError> {
        Ok(objects()?
            .into_iter()
            .filter_map(|(path, interfaces)| {
                let props = interfaces.get("org.freedesktop.UDisks2.Drive")?;
                Some(DriveInfo {
                    id: path.to_string(),
                    vendor: string(props, "Vendor"),
                    model: string(props, "Model"),
                    bus: string(props, "ConnectionBus"),
                })
            })
            .collect())
    }

    fn blocks(&self) -> Result<Vec<BlockInfo>, UdisksError> {
        Ok(objects()?
            .into_iter()
            .filter_map(|(path, interfaces)| {
                let block = interfaces.get("org.freedesktop.UDisks2.Block")?;
                let drive = block
                    .get("Drive")
                    .and_then(|v| OwnedObjectPath::try_from(v.clone()).ok())?;
                let mount_points = interfaces
                    .get("org.freedesktop.UDisks2.Filesystem")
                    .and_then(|f| f.get("MountPoints"))
                    .and_then(|v| Vec::<Vec<u8>>::try_from(v.clone()).ok())
                    .map(|list| {
                        list.iter()
                            .map(|raw| {
                                PathBuf::from(
                                    String::from_utf8_lossy(
                                        raw.split(|b| *b == 0).next().unwrap_or(&[]),
                                    )
                                    .into_owned(),
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                Some(BlockInfo {
                    id: path.to_string(),
                    drive: drive.to_string(),
                    device: block.get("Device").and_then(bytes).unwrap_or_default(),
                    fs_type: string(block, "IdType"),
                    mount_points,
                })
            })
            .collect())
    }

    fn mount(&self, block: &str) -> Result<PathBuf, UdisksError> {
        let connection = Connection::system().map_err(convert)?;
        let proxy = Proxy::new(
            &connection,
            SERVICE,
            block.to_string(),
            "org.freedesktop.UDisks2.Filesystem",
        )
        .map_err(convert)?;
        proxy
            .call::<_, _, String>("Mount", &(options(),))
            .map(PathBuf::from)
            .map_err(convert)
    }

    fn unmount(&self, block: &str) -> Result<(), UdisksError> {
        // No "force" option: a busy iPod stays mounted.
        call_on(block, "org.freedesktop.UDisks2.Filesystem", "Unmount")
    }

    fn eject(&self, drive: &str) -> Result<(), UdisksError> {
        call_on(drive, "org.freedesktop.UDisks2.Drive", "Eject")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use podsync_core::udisks::find_ipods;

    /// Reads the real system bus (read-only: no mount, unmount or eject). Run by hand with
    /// `cargo test -p podsync udisks_dbus -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs udisks2 on the system bus"]
    fn reads_the_real_system_bus() {
        let ud = ZbusUdisks;
        assert!(ud.available(), "udisks2 should answer on the system bus");
        let drives = ud.drives().unwrap();
        let blocks = ud.blocks().unwrap();
        println!("{} drives, {} block devices", drives.len(), blocks.len());
        for d in &drives {
            println!(
                "drive {} vendor={:?} model={:?} bus={:?}",
                d.id, d.vendor, d.model, d.bus
            );
        }
        for b in blocks.iter().filter(|b| !b.device.is_empty()).take(6) {
            println!(
                "block {} dev={} fs={:?} mounts={:?}",
                b.id, b.device, b.fs_type, b.mount_points
            );
        }
        println!("iPods: {:?}", find_ipods(&ud).unwrap());
    }
}
