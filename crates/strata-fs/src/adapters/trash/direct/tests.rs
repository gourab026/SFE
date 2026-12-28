// SPDX-License-Identifier: MIT

use std::os::unix::fs::symlink;

use super::*;
use crate::test_support::PrivateContext;

/// A Trash of its own; nothing here touches the real one.
struct Trash {
    directory: tempfile::TempDir,
    root: PathBuf,
}

impl Trash {
    fn at(place: &str) -> Self {
        let directory = tempfile::tempdir().expect("directory");
        let root = directory.path().join(place);
        fs::create_dir_all(root.join("files")).expect("files");
        fs::create_dir_all(root.join("info")).expect("info");
        Self { directory, root }
    }

    fn item(&self, name: &str) -> PathBuf {
        self.root.join("files").join(name)
    }

    fn note(&self, name: &str) -> PathBuf {
        self.root.join("info").join(format!("{name}.trashinfo"))
    }

    fn with_note(&self, name: &str) {
        fs::write(self.note(name), "[Trash Info]\nPath=/x\n").expect("note");
    }

    fn folder(&self, name: &str) -> PathBuf {
        let inner = self.item(name).join("a/b");
        fs::create_dir_all(&inner).expect("folders");
        for index in 0..20 {
            fs::write(inner.join(index.to_string()), "x").expect("file");
        }
        self.with_note(name);
        inner
    }

    fn uid() -> u32 {
        rustix::process::getuid().as_raw()
    }

    fn as_home(&self) -> TrashFolders {
        TrashFolders {
            files: vec![self.root.join("files")],
            uid: Self::uid(),
        }
    }

    fn as_drive(&self) -> TrashFolders {
        TrashFolders {
            files: vec!["/nonexistent/files".into(), self.root.join("files")],
            uid: Self::uid(),
        }
    }
}

fn delete(
    folders: &TrashFolders,
    target: &Path,
    cancellable: &gio::Cancellable,
) -> Option<Result<(), TrashFailure>> {
    let info = gio::FileInfo::new();
    let uri = glib::filename_to_uri(target, None).expect("uri");
    info.set_attribute_string(gio::FILE_ATTRIBUTE_STANDARD_TARGET_URI, &uri);
    PrivateContext::new()
        .block_on(folders.delete(&info, cancellable, None, Deadline::default()))
        .map(|result| result.map_err(|error| error.failure))
}

fn delete_now(folders: &TrashFolders, target: &Path) -> Option<Result<(), TrashFailure>> {
    delete(folders, target, &gio::Cancellable::new())
}

#[test]
fn a_folder_goes_with_its_contents_and_its_note() {
    let trash = Trash::at("Trash");
    trash.folder("big box");
    trash.folder("other");
    assert_eq!(
        delete_now(&trash.as_home(), &trash.item("big box")),
        Some(Ok(()))
    );
    assert!(!trash.item("big box").exists() && !trash.note("big box").exists());
    assert!(trash.item("other/a/b/19").exists() && trash.note("other").exists());
}

#[test]
fn write_protected_folders_inside_are_deleted() {
    let trash = Trash::at("Trash");
    let inner = trash.folder("modules");
    for folder in [inner.as_path(), inner.parent().expect("parent")] {
        fs::set_permissions(folder, fs::Permissions::from_mode(0o555)).expect("lock");
    }
    assert_eq!(
        delete_now(&trash.as_home(), &trash.item("modules")),
        Some(Ok(()))
    );
    assert!(!trash.item("modules").exists());
}

#[test]
fn a_link_is_deleted_and_what_it_points_to_stays() {
    let trash = Trash::at("Trash");
    let kept = trash.directory.path().join("kept");
    fs::create_dir(&kept).expect("folder");
    fs::write(kept.join("file"), "x").expect("file");
    fs::set_permissions(&kept, fs::Permissions::from_mode(0o555)).expect("lock");
    symlink(&kept, trash.item("link")).expect("link");
    trash.folder("box");
    symlink(&kept, trash.item("box/link")).expect("link");
    for name in ["link", "box"] {
        assert_eq!(
            delete_now(&trash.as_home(), &trash.item(name)),
            Some(Ok(()))
        );
    }
    let mode = kept.metadata().expect("kept").permissions().mode();
    assert_eq!((kept.join("file").exists(), mode & 0o777), (true, 0o555));
    fs::set_permissions(&kept, fs::Permissions::from_mode(0o755)).expect("unlock");
}

#[test]
fn an_item_already_gone_only_loses_its_note() {
    let trash = Trash::at("Trash");
    trash.with_note("gone");
    assert_eq!(
        delete_now(&trash.as_home(), &trash.item("gone")),
        Some(Ok(()))
    );
    assert!(!trash.note("gone").exists());
}

#[test]
fn a_cancelled_deletion_keeps_the_note() {
    let trash = Trash::at("Trash");
    trash.folder("box");
    let cancellable = gio::Cancellable::new();
    cancellable.cancel();
    assert_eq!(
        delete(&trash.as_home(), &trash.item("box"), &cancellable),
        Some(Err(TrashFailure::Cancelled))
    );
    assert!(trash.item("box/a/b/19").exists() && trash.note("box").exists());
}

#[test]
fn only_items_directly_in_a_trash_folder_are_touched() {
    let trash = Trash::at("Trash");
    trash.folder("box");
    let outside = trash.directory.path().join("outside");
    fs::write(&outside, "x").expect("file");
    for target in [
        outside.clone(),
        trash.item("box/a"),
        trash.item(".."),
        trash.note("box"),
    ] {
        assert_eq!(delete_now(&trash.as_home(), &target), None, "{target:?}");
    }
    assert!(outside.exists() && trash.item("box/a/b/19").exists());
}

#[test]
fn a_trash_on_a_drive_must_be_safe_and_the_users_own() {
    let own = Trash::at(&format!(".Trash-{}", Trash::uid()));
    own.folder("box");
    let mut other = own.as_drive();
    other.uid += 1;
    assert_eq!(delete_now(&other, &own.item("box")), None);
    assert_eq!(delete_now(&own.as_drive(), &own.item("box")), Some(Ok(())));

    let shared = Trash::at(&format!(".Trash/{}", Trash::uid()));
    shared.folder("box");
    let top = shared.directory.path().join(".Trash");
    fs::set_permissions(&top, fs::Permissions::from_mode(0o777)).expect("mode");
    assert_eq!(delete_now(&shared.as_drive(), &shared.item("box")), None);
    fs::set_permissions(&top, fs::Permissions::from_mode(0o1777)).expect("mode");
    assert_eq!(
        delete_now(&shared.as_drive(), &shared.item("box")),
        Some(Ok(()))
    );

    let linked = Trash::at("elsewhere");
    linked.folder("box");
    let root = linked.directory.path().join(".Trash-linked");
    fs::create_dir(&root).expect("root");
    symlink(linked.root.join("files"), root.join("files")).expect("link");
    let folders = TrashFolders {
        files: vec!["/nonexistent/files".into(), root.join("files")],
        uid: Trash::uid(),
    };
    assert_eq!(delete_now(&folders, &root.join("files/box")), None);
    assert!(linked.item("box").exists());
}

#[test]
fn everything_inside_is_counted_and_links_are_not_followed() {
    let trash = Trash::at("Trash");
    let inner = trash.folder("box");
    let outside = trash.directory.path().join("outside");
    fs::create_dir(&outside).expect("folder");
    fs::write(outside.join("file"), "xxxx").expect("file");
    symlink(&outside, inner.join("link")).expect("link");
    let count = |target: &Path| {
        let info = gio::FileInfo::new();
        let uri = glib::filename_to_uri(target, None).expect("uri");
        info.set_attribute_string(gio::FILE_ATTRIBUTE_STANDARD_TARGET_URI, &uri);
        PrivateContext::new().block_on(trash.as_home().measure(&info, &gio::Cancellable::new()))
    };
    let found = count(&trash.item("box")).expect("measured");
    assert_eq!((found.item_count, found.total_size), (2 + 20 + 1, 20));
    assert!(!found.truncated());
    assert_eq!(count(&outside), None);
}
