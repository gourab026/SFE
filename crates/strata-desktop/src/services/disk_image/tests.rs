// SPDX-License-Identifier: MIT

use super::*;
use std::cell::{Cell, RefCell};

const LOOP0: &str = "/org/freedesktop/UDisks2/block_devices/loop0";
const PART1: &str = "/org/freedesktop/UDisks2/block_devices/loop0p1";
const PART2: &str = "/org/freedesktop/UDisks2/block_devices/loop0p2";
const FOLDER: &str = "/run/media/user/DISC";

/// UDisks with one loop device, whose objects appear when it is set up.
#[derive(Default)]
struct FakeUdisks {
    present: Cell<bool>,
    objects: Objects,
    mount_error: Option<&'static str>,
    calls: RefCell<Vec<String>>,
}

impl FakeUdisks {
    fn record(&self, call: &str, object: &str) {
        self.calls.borrow_mut().push(format!("{call} {object}"));
    }

    fn called(&self) -> Vec<String> {
        self.calls.borrow().clone()
    }
}

impl Udisks for FakeUdisks {
    fn objects(&self) -> Result<Objects, glib::Error> {
        Ok(if self.present.get() {
            self.objects.clone()
        } else {
            Objects::new()
        })
    }

    fn set_up_loop(&self, _image: &File) -> Result<String, glib::Error> {
        self.record("set up", LOOP0);
        self.present.set(true);
        Ok(LOOP0.to_owned())
    }

    fn mount(&self, object: &str) -> Result<PathBuf, glib::Error> {
        self.record("mount", object);
        match self.mount_error {
            Some(message) => Err(glib::Error::new(gio::IOErrorEnum::Failed, message)),
            None => Ok(FOLDER.into()),
        }
    }

    fn detach_when_unmounted(&self, object: &str) -> Result<(), glib::Error> {
        self.record("detach later", object);
        Ok(())
    }

    fn delete_loop(&self, object: &str) -> Result<(), glib::Error> {
        self.record("delete", object);
        Ok(())
    }
}

fn bytes(path: &str) -> glib::Variant {
    let mut bytes = path.as_bytes().to_vec();
    bytes.push(0);
    bytes.to_variant()
}

fn filesystem(mounted_at: &[&str]) -> (String, Properties) {
    let points = mounted_at.iter().map(|path| bytes(path));
    let points = glib::Variant::array_from_iter::<Vec<u8>>(points);
    let properties = Properties::from([("MountPoints".to_owned(), points)]);
    (FILESYSTEM.to_owned(), properties)
}

fn backed_by(image: &Path) -> (String, Properties) {
    let backing = bytes(image.to_str().expect("UTF-8 path"));
    let properties = Properties::from([("BackingFile".to_owned(), backing)]);
    (LOOP.to_owned(), properties)
}

fn partition(kind: &str) -> HashMap<String, Properties> {
    let table = glib::variant::ObjectPath::try_from(LOOP0.to_owned()).expect("object path");
    HashMap::from([
        filesystem(&[]),
        (
            PARTITION.to_owned(),
            Properties::from([("Table".to_owned(), table.to_variant())]),
        ),
        (
            BLOCK.to_owned(),
            Properties::from([("IdType".to_owned(), kind.to_variant())]),
        ),
    ])
}

fn image() -> tempfile::NamedTempFile {
    tempfile::NamedTempFile::new().expect("image file")
}

#[test]
fn a_new_image_is_mounted_and_detached_with_its_last_use() {
    let image = image();
    let udisks = FakeUdisks {
        objects: Objects::from([(LOOP0.to_owned(), HashMap::from([filesystem(&[])]))]),
        ..FakeUdisks::default()
    };
    assert_eq!(
        mount_image(&udisks, image.path(), Duration::ZERO),
        Ok(FOLDER.into())
    );
    assert_eq!(
        udisks.called(),
        [
            format!("set up {LOOP0}"),
            format!("mount {LOOP0}"),
            format!("detach later {LOOP0}"),
        ]
    );
}

#[test]
fn an_image_that_is_mounted_already_is_not_set_up_again() {
    let image = image();
    let path = image.path().canonicalize().expect("image path");
    let udisks = FakeUdisks {
        present: Cell::new(true),
        objects: Objects::from([(
            LOOP0.to_owned(),
            HashMap::from([backed_by(&path), filesystem(&[FOLDER])]),
        )]),
        ..FakeUdisks::default()
    };
    assert_eq!(
        mount_image(&udisks, image.path(), Duration::ZERO),
        Ok(FOLDER.into())
    );
    assert!(udisks.called().is_empty(), "{:?}", udisks.called());
}

#[test]
fn an_image_with_partitions_mounts_the_one_that_holds_the_disc() {
    let image = image();
    let udisks = FakeUdisks {
        objects: Objects::from([
            (LOOP0.to_owned(), HashMap::new()),
            (PART1.to_owned(), partition("vfat")),
            (PART2.to_owned(), partition("iso9660")),
        ]),
        ..FakeUdisks::default()
    };
    mount_image(&udisks, image.path(), Duration::ZERO).expect("mounted");
    assert!(udisks.called().contains(&format!("mount {PART2}")));
}

#[test]
fn a_failed_mount_leaves_no_loop_device() {
    let with_filesystem = Objects::from([(LOOP0.to_owned(), HashMap::from([filesystem(&[])]))]);
    let without = Objects::from([(LOOP0.to_owned(), HashMap::new())]);
    for (objects, mount_error, expected) in [
        (without, None, MountImageError::NoFilesystem),
        (
            with_filesystem,
            Some("wrong fs type"),
            MountImageError::Failed("wrong fs type".to_owned()),
        ),
    ] {
        let image = image();
        let udisks = FakeUdisks {
            objects,
            mount_error,
            ..FakeUdisks::default()
        };
        assert_eq!(
            mount_image(&udisks, image.path(), Duration::ZERO),
            Err(expected)
        );
        assert_eq!(udisks.called().last(), Some(&format!("delete {LOOP0}")));
    }
}

#[test]
fn a_closed_password_prompt_is_not_a_failure() {
    let dismissed = gio::DBusError::new_for_dbus_error(DISMISSED, "Not authorized");
    assert_eq!(MountImageError::from(dismissed), MountImageError::Dismissed);
    let missing = glib::Error::new(gio::DBusError::ServiceUnknown, "no such service");
    assert_eq!(MountImageError::from(missing), MountImageError::Unavailable);
}
