// SPDX-License-Identifier: MIT

//! Mounts disc images read-only through UDisks. The loop device goes away again when
//! the image is unmounted.

use std::{
    collections::HashMap,
    fs::File,
    os::unix::ffi::OsStringExt,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use glib::prelude::*;

const BUS_NAME: &str = "org.freedesktop.UDisks2";
const MANAGER_PATH: &str = "/org/freedesktop/UDisks2/Manager";
const MANAGER: &str = "org.freedesktop.UDisks2.Manager";
const BLOCK: &str = "org.freedesktop.UDisks2.Block";
const FILESYSTEM: &str = "org.freedesktop.UDisks2.Filesystem";
const LOOP: &str = "org.freedesktop.UDisks2.Loop";
const PARTITION: &str = "org.freedesktop.UDisks2.Partition";
const ALREADY_MOUNTED: &str = "org.freedesktop.UDisks2.Error.AlreadyMounted";
const DISMISSED: &str = "org.freedesktop.UDisks2.Error.NotAuthorizedDismissed";
/// UDisks learns about the file system on a new loop device a moment later.
const PROBE_TIMEOUT: Duration = Duration::from_secs(5);
const PROBE_INTERVAL: Duration = Duration::from_millis(100);

#[cfg(test)]
mod tests;

#[derive(Debug, PartialEq, Eq)]
pub enum MountImageError {
    /// The user closed the password prompt.
    Dismissed,
    /// UDisks is not running and cannot be started.
    Unavailable,
    NoFilesystem,
    Failed(String),
}

impl From<glib::Error> for MountImageError {
    fn from(error: glib::Error) -> Self {
        if remote_error(&error).as_deref() == Some(DISMISSED) {
            return Self::Dismissed;
        }
        if error.matches(gio::DBusError::ServiceUnknown)
            || error.matches(gio::DBusError::NameHasNoOwner)
        {
            return Self::Unavailable;
        }
        let mut error = error;
        gio::DBusError::strip_remote_error(&mut error);
        Self::Failed(error.message().to_owned())
    }
}

fn remote_error(error: &glib::Error) -> Option<glib::GString> {
    gio::DBusError::remote_error(error)
}

type Properties = HashMap<String, glib::Variant>;
/// Every UDisks object with its interfaces.
type Objects = HashMap<String, HashMap<String, Properties>>;

trait Udisks {
    fn objects(&self) -> Result<Objects, glib::Error>;
    fn set_up_loop(&self, image: &File) -> Result<String, glib::Error>;
    fn mount(&self, object: &str) -> Result<PathBuf, glib::Error>;
    fn detach_when_unmounted(&self, object: &str) -> Result<(), glib::Error>;
    fn delete_loop(&self, object: &str) -> Result<(), glib::Error>;
}

/// Mounts `image`, or finds where it is mounted already, and returns that folder.
/// Blocks, for as long as a password prompt is open.
pub fn mount_disk_image(image: &Path) -> Result<PathBuf, MountImageError> {
    let system = SystemUdisks {
        connection: gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE)?,
    };
    mount_image(&system, image, PROBE_TIMEOUT)
}

fn mount_image(
    udisks: &impl Udisks,
    image: &Path,
    probe_timeout: Duration,
) -> Result<PathBuf, MountImageError> {
    let io_failure = |error: std::io::Error| {
        MountImageError::Failed(strata_core::error_text::io_error_message(&error))
    };
    let image = image.canonicalize().map_err(io_failure)?;
    let file = File::open(&image).map_err(io_failure)?;
    if let Some(device) = loop_backed_by(&udisks.objects()?, &image) {
        return mount_loop(udisks, &device, probe_timeout);
    }
    let device = udisks.set_up_loop(&file)?;
    match mount_loop(udisks, &device, probe_timeout) {
        Ok(folder) => {
            if let Err(error) = udisks.detach_when_unmounted(&device) {
                tracing::warn!(%error, "the disc image keeps its loop device after unmounting");
            }
            Ok(folder)
        }
        Err(error) => {
            if let Err(error) = udisks.delete_loop(&device) {
                tracing::warn!(%error, "could not remove the disc image's loop device");
            }
            Err(error)
        }
    }
}

fn mount_loop(
    udisks: &impl Udisks,
    device: &str,
    probe_timeout: Duration,
) -> Result<PathBuf, MountImageError> {
    let deadline = Instant::now() + probe_timeout;
    let filesystem = loop {
        let objects = udisks.objects()?;
        if let Some(filesystem) = filesystem_on(&objects, device) {
            if let Some(folder) = mount_point(&objects, &filesystem) {
                return Ok(folder);
            }
            break filesystem;
        }
        if Instant::now() >= deadline {
            return Err(MountImageError::NoFilesystem);
        }
        std::thread::sleep(PROBE_INTERVAL);
    };
    match udisks.mount(&filesystem) {
        // The desktop's automounter may be faster.
        Err(error) if remote_error(&error).as_deref() == Some(ALREADY_MOUNTED) => {
            mount_point(&udisks.objects()?, &filesystem).ok_or_else(|| error.into())
        }
        mounted => Ok(mounted?),
    }
}

fn loop_backed_by(objects: &Objects, image: &Path) -> Option<String> {
    objects
        .iter()
        .find(|(_, interfaces)| {
            interfaces
                .get(LOOP)
                .and_then(|properties| properties.get("BackingFile"))
                .and_then(path_value)
                .is_some_and(|backing| backing == image)
        })
        .map(|(object, _)| object.clone())
}

/// The file system of the whole image, or of its first partition that has one. Images
/// that also start from a USB stick have both.
fn filesystem_on(objects: &Objects, device: &str) -> Option<String> {
    let has_filesystem = |object: &str| {
        objects
            .get(object)
            .is_some_and(|interfaces| interfaces.contains_key(FILESYSTEM))
    };
    if has_filesystem(device) {
        return Some(device.to_owned());
    }
    let mut partitions: Vec<_> = objects
        .iter()
        .filter(|(object, interfaces)| {
            has_filesystem(object)
                && interfaces
                    .get(PARTITION)
                    .and_then(|properties| properties.get("Table"))
                    .and_then(|table| table.get::<glib::variant::ObjectPath>())
                    .is_some_and(|table| table.as_str() == device)
        })
        .map(|(object, interfaces)| (!is_disc_filesystem(interfaces), object))
        .collect();
    partitions.sort();
    partitions.first().map(|(_, object)| (*object).clone())
}

fn is_disc_filesystem(interfaces: &HashMap<String, Properties>) -> bool {
    interfaces
        .get(BLOCK)
        .and_then(|properties| properties.get("IdType"))
        .and_then(glib::Variant::str)
        .is_some_and(|kind| kind == "iso9660" || kind == "udf")
}

fn mount_point(objects: &Objects, filesystem: &str) -> Option<PathBuf> {
    let points = objects
        .get(filesystem)?
        .get(FILESYSTEM)?
        .get("MountPoints")?;
    points.iter().find_map(|point| path_value(&point))
}

/// UDisks sends paths as NUL-terminated bytes, empty for none.
fn path_value(value: &glib::Variant) -> Option<PathBuf> {
    let mut bytes = value.get::<Vec<u8>>()?;
    if bytes.last() == Some(&0) {
        bytes.pop();
    }
    (!bytes.is_empty()).then(|| std::ffi::OsString::from_vec(bytes).into())
}

struct SystemUdisks {
    connection: gio::DBusConnection,
}

impl SystemUdisks {
    fn call(
        &self,
        object: &str,
        interface: &str,
        method: &str,
        parameters: Option<&glib::Variant>,
        files: Option<&gio::UnixFDList>,
    ) -> Result<glib::Variant, glib::Error> {
        self.connection
            .call_with_unix_fd_list_sync(
                Some(BUS_NAME),
                object,
                interface,
                method,
                parameters,
                None,
                gio::DBusCallFlags::ALLOW_INTERACTIVE_AUTHORIZATION,
                i32::MAX,
                files,
                gio::Cancellable::NONE,
            )
            .map(|(reply, _)| reply)
    }
}

fn no_options() -> glib::Variant {
    glib::VariantDict::new(None).end()
}

fn unexpected_reply() -> glib::Error {
    glib::Error::new(
        gio::IOErrorEnum::InvalidData,
        "Unexpected reply from UDisks",
    )
}

impl Udisks for SystemUdisks {
    fn objects(&self) -> Result<Objects, glib::Error> {
        let reply = self.call(
            "/org/freedesktop/UDisks2",
            "org.freedesktop.DBus.ObjectManager",
            "GetManagedObjects",
            None,
            None,
        )?;
        type Reply = HashMap<glib::variant::ObjectPath, HashMap<String, Properties>>;
        let (objects,) = reply.get::<(Reply,)>().ok_or_else(unexpected_reply)?;
        Ok(objects
            .into_iter()
            .map(|(object, interfaces)| (object.as_str().to_owned(), interfaces))
            .collect())
    }

    fn set_up_loop(&self, image: &File) -> Result<String, glib::Error> {
        let file = image
            .try_clone()
            .map_err(|error| glib::Error::new(gio::IOErrorEnum::Failed, &error.to_string()))?;
        let options = glib::VariantDict::new(None);
        options.insert("read-only", true);
        let parameters =
            glib::Variant::tuple_from_iter([glib::variant::Handle(0).to_variant(), options.end()]);
        let reply = self.call(
            MANAGER_PATH,
            MANAGER,
            "LoopSetup",
            Some(&parameters),
            Some(&gio::UnixFDList::from_array([file])),
        )?;
        reply
            .get::<(glib::variant::ObjectPath,)>()
            .map(|(object,)| object.as_str().to_owned())
            .ok_or_else(unexpected_reply)
    }

    fn mount(&self, object: &str) -> Result<PathBuf, glib::Error> {
        let parameters = glib::Variant::tuple_from_iter([no_options()]);
        self.call(object, FILESYSTEM, "Mount", Some(&parameters), None)?
            .get::<(String,)>()
            .map(|(folder,)| folder.into())
            .ok_or_else(unexpected_reply)
    }

    fn detach_when_unmounted(&self, object: &str) -> Result<(), glib::Error> {
        let parameters = glib::Variant::tuple_from_iter([true.to_variant(), no_options()]);
        self.call(object, LOOP, "SetAutoclear", Some(&parameters), None)
            .map(drop)
    }

    fn delete_loop(&self, object: &str) -> Result<(), glib::Error> {
        let parameters = glib::Variant::tuple_from_iter([no_options()]);
        self.call(object, LOOP, "Delete", Some(&parameters), None)
            .map(drop)
    }
}
