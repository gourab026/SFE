// SPDX-License-Identifier: MIT

use std::{
    fs,
    io::{Cursor, Read, Seek, SeekFrom},
    os::unix::fs::{PermissionsExt, symlink},
    path::Path,
    sync::atomic::AtomicBool,
};

use super::{MAX_ENTRIES, PackError, pack, zip_name};

fn names(file: fs::File) -> Vec<String> {
    let archive = zip::ZipArchive::new(file).expect("zip");
    let mut names: Vec<String> = archive
        .file_names()
        .map(|name| name.expect("name").into_owned())
        .collect();
    names.sort();
    names
}

fn contents(mut file: fs::File, name: &str) -> String {
    file.seek(SeekFrom::Start(0)).expect("rewind");
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).expect("read");
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).expect("zip");
    let mut text = String::new();
    archive
        .by_name(name)
        .expect("entry")
        .read_to_string(&mut text)
        .expect("text");
    text
}

fn not_cancelled() -> AtomicBool {
    AtomicBool::new(false)
}

#[test]
fn the_zip_keeps_subfolders_and_is_named_after_the_folder() {
    let root = tempfile::tempdir().expect("fixture");
    let folder = root.path().join("Trip");
    fs::create_dir_all(folder.join("day 1")).expect("folder");
    fs::create_dir_all(folder.join("empty")).expect("folder");
    fs::write(folder.join("day 1/photo.jpg"), b"pixels").expect("file");
    fs::write(folder.join("notes.txt"), b"hello").expect("file");
    let scratch = tempfile::tempdir().expect("scratch");

    let zip = pack(&folder, scratch.path(), &not_cancelled()).expect("pack");
    assert_eq!(zip_name(&folder), "Trip.zip");
    assert_eq!(
        names(zip.try_clone().expect("clone")),
        [
            "Trip/",
            "Trip/day 1/",
            "Trip/day 1/photo.jpg",
            "Trip/empty/",
            "Trip/notes.txt"
        ]
    );
    assert_eq!(contents(zip, "Trip/day 1/photo.jpg"), "pixels");
    assert_eq!(
        fs::read_dir(scratch.path()).expect("scratch").count(),
        0,
        "the zip is unnamed"
    );
}

#[test]
fn links_pipes_and_unreadable_files_are_left_out() {
    let root = tempfile::tempdir().expect("fixture");
    let secret = root.path().join("secret.txt");
    fs::write(&secret, b"private").expect("file");
    let folder = root.path().join("Share");
    fs::create_dir(&folder).expect("folder");
    fs::write(folder.join("kept.txt"), b"kept").expect("file");
    symlink(&secret, folder.join("link.txt")).expect("file link");
    symlink(root.path(), folder.join("outside")).expect("folder link");
    rustix::fs::mkfifoat(
        rustix::fs::CWD,
        folder.join("pipe"),
        rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR,
    )
    .expect("fifo");
    let locked = folder.join("locked.txt");
    fs::write(&locked, b"locked").expect("file");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).expect("chmod");
    let scratch = tempfile::tempdir().expect("scratch");

    let zip = pack(&folder, scratch.path(), &not_cancelled()).expect("pack");
    let listed = names(zip);
    // Root reads any file, so it only shows the locked file is never a failure.
    if rustix::process::geteuid().is_root() {
        assert!(listed.contains(&"Share/kept.txt".to_owned()));
    } else {
        assert_eq!(listed, ["Share/", "Share/kept.txt"]);
    }
    assert!(
        !listed
            .iter()
            .any(|name| name.contains("link") || name.contains("outside"))
    );
}

#[test]
fn too_many_items_are_refused_before_anything_is_written() {
    let root = tempfile::tempdir().expect("fixture");
    for index in 0..=MAX_ENTRIES {
        fs::write(root.path().join(index.to_string()), b"").expect("file");
    }
    let scratch = tempfile::tempdir().expect("scratch");
    let packed = pack(root.path(), &scratch.path().join("never"), &not_cancelled());
    assert_eq!(packed.err(), Some(PackError::TooLarge));
    assert!(!scratch.path().join("never").exists());
}

#[test]
fn a_set_cancel_flag_stops_packing() {
    let root = tempfile::tempdir().expect("fixture");
    fs::write(root.path().join("a.txt"), b"a").expect("file");
    let scratch = tempfile::tempdir().expect("scratch");
    let packed = pack(root.path(), scratch.path(), &AtomicBool::new(true));
    assert_eq!(packed.err(), Some(PackError::Cancelled));
}

#[test]
fn an_unreadable_folder_is_an_error_not_an_empty_zip() {
    let scratch = tempfile::tempdir().expect("scratch");
    let packed = pack(
        Path::new("/nonexistent/sfe"),
        scratch.path(),
        &not_cancelled(),
    );
    assert!(matches!(packed.err(), Some(PackError::Io(_))));
}
