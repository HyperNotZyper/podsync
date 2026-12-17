//! UDisks2 on the system bus (Linux only): the real implementation of
//! [`podsync_core::udisks::Udisks`]. It only calls `GetManagedObjects` (read), `Filesystem.Mount`,
//! `Filesystem.Unmount` (without force) and `Drive.Eject`. There is no sudo, no pkexec, no fsck.
//! Every call sets `auth.no_user_interaction`, so a polkit refusal comes back as an error to show.

use podsync_core::udisks::{BlockInfo, DriveInfo, Udisks, UdisksError};
use std::collections::HashMap;
use std::path::PathBuf;
use zbus::{Connection, OwnedObjectPath, OwnedVariant, Proxy, Variant};

const SERVICE: &str = "org.freedesktop.UDisks2";
const ROOT: &str = "/org/freedesktop/UDisks2";

type Properties = HashMap<String, OwnedVariant>;
type Objects = HashMap<OwnedObjectPath, HashMap<String, Properties>>;

pub struct ZbusUdisks;

/// Sorts a D-Bus error into the kinds the UI knows. Errors that are not a plain method error
/// (zbus 6 reports the standard D-Bus ones separately) are matched on their text.
fn convert(error: zbus::Error) -> UdisksError {
    let (name, detail) = match &error {
        zbus::Error::MethodError(name, description, _) => (
            name.as_str().to_string(),
            description.clone().unwrap_or_else(|| name.to_string()),
        ),
        other => (format!("{other:?}"), other.to_string()),
    };
    if name.ends_with("Error.DeviceBusy") || name.contains("DeviceBusy") {
        return UdisksError::Busy(detail);
    }
    if name.contains("NotAuthorized") {
        return UdisksError::NotAuthorized(detail);
    }
    if name.ends_with("Error.ServiceUnknown")
        || name.contains("ServiceUnknown")
        || name.contains("NameHasNoOwner")
    {
        return UdisksError::Unavailable(detail);
    }
    if matches!(error, zbus::Error::MethodError(..)) {
        return UdisksError::Other(detail);
    }
    UdisksError::Unavailable(detail)
}

fn string(props: &Properties, key: &str) -> String {
    props
        .get(key)
        .and_then(|v| String::try_from(v.clone()).ok())
        .unwrap_or_default()
}

/// A NUL-terminated byte string (`ay`), as UDisks2 sends paths.
fn bytes(value: &OwnedVariant) -> Option<String> {
    let raw = Vec::<u8>::try_from(value.clone()).ok()?;
    Some(String::from_utf8_lossy(raw.split(|b| *b == 0).next().unwrap_or(&[])).into_owned())
}

fn objects() -> Result<Objects, UdisksError> {
    zbus::block_on(async {
        let connection = Connection::system().await?;
        let proxy = Proxy::new(
            &connection,
            SERVICE,
            ROOT,
            "org.freedesktop.DBus.ObjectManager",
        )
        .await?;
        proxy
            .call::<_, _, Objects>("GetManagedObjects", &())
            .await
    })
    .map_err(convert)
}

fn options() -> HashMap<&'static str, Variant<'static>> {
    HashMap::from([("auth.no_user_interaction", Variant::from(true))])
}

fn call_on(path: &str, interface: &str, method: &str) -> Result<(), UdisksError> {
    zbus::block_on(async {
        let connection = Connection::system().await?;
        let proxy = Proxy::new(
            &connection,
            SERVICE,
            path.to_string(),
            interface.to_string(),
        )
        .await?;
        proxy.call::<_, _, ()>(method, &(options(),)).await
    })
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
        zbus::block_on(async {
            let connection = Connection::system().await?;
            let proxy = Proxy::new(
                &connection,
                SERVICE,
                block.to_string(),
                "org.freedesktop.UDisks2.Filesystem",
            )
            .await?;
            proxy
                .call::<_, _, String>("Mount", &(options(),))
                .await
        })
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