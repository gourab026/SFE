// SPDX-License-Identifier: MIT

use std::path::PathBuf;

use rustix::fs::setxattr;

use super::*;

/// The smallest JPEG the reader accepts, with no EXIF yet.
const JPEG: &[u8] = b"\xff\xd8\xff\xe0\0\x07JFIF\0\xff\xda\0\x02data\xff\xd9";

struct Picture {
    _folder: tempfile::TempDir,
    path: PathBuf,
}

fn picture() -> Picture {
    let folder = tempfile::tempdir().expect("folder");
    let path = folder.path().join("photo.jpg");
    fs::write(&path, JPEG).expect("picture");
    Picture {
        _folder: folder,
        path,
    }
}

fn names_beside(path: &Path) -> Vec<OsString> {
    fs::read_dir(path.parent().expect("folder"))
        .expect("listing")
        .map(|entry| entry.expect("entry").file_name())
        .collect()
}

#[test]
fn a_rotated_picture_keeps_its_permissions_and_tags() {
    let picture = picture();
    fs::set_permissions(&picture.path, fs::Permissions::from_mode(0o640)).expect("mode");
    let tagged = setxattr(&picture.path, "user.xdg.tags", b"Red", XattrFlags::empty()).is_ok();

    rotate_picture(&picture.path, Turn::Right).expect("rotated");

    assert!(fs::read(&picture.path).expect("read").len() > JPEG.len());
    let saved = File::open(&picture.path).expect("open");
    assert_eq!(saved.metadata().expect("metadata").mode() & 0o7777, 0o640);
    if tagged {
        let tags = attribute(&saved, &"user.xdg.tags".into());
        assert_eq!(tags.as_deref(), Some(b"Red".as_slice()));
    }
    assert_eq!(names_beside(&picture.path), ["photo.jpg"]);
}

#[test]
fn turns_add_up_and_each_one_is_newer_by_a_second() {
    let picture = picture();
    let mut seconds = fs::metadata(&picture.path).expect("metadata").mtime();
    for _ in 0..4 {
        rotate_picture(&picture.path, Turn::Right).expect("rotated");
        let now = fs::metadata(&picture.path).expect("metadata").mtime();
        assert!(now > seconds, "thumbnails are kept by the second");
        seconds = now;
    }
    let once = fs::read(&picture.path).expect("four turns");
    for _ in 0..4 {
        rotate_picture(&picture.path, Turn::Left).expect("rotated");
    }
    assert_eq!(fs::read(&picture.path).expect("four back"), once);
}

#[test]
fn a_link_stays_a_link_and_its_picture_is_turned() {
    let picture = picture();
    let link = picture.path.with_file_name("link.jpg");
    std::os::unix::fs::symlink("photo.jpg", &link).expect("link");
    rotate_picture(&link, Turn::Left).expect("rotated");
    assert!(fs::symlink_metadata(&link).expect("link").is_symlink());
    assert_ne!(fs::read(&picture.path).expect("picture"), JPEG);
}

#[test]
fn a_picture_that_changed_meanwhile_is_left_alone() {
    let picture = picture();
    let before = fs::metadata(&picture.path).expect("metadata");
    fs::write(&picture.path, b"somebody else saved this").expect("changed");
    for rotated in [
        Rotated::Whole(b"rotated".to_vec()),
        Rotated::Splice {
            offset: 0,
            replaced: 2,
            bytes: b"xx".to_vec(),
        },
    ] {
        assert_eq!(
            save(&picture.path, &before, &rotated).expect("no failure"),
            Err(changed())
        );
    }
    assert_eq!(
        fs::read(&picture.path).expect("read"),
        b"somebody else saved this"
    );
    assert_eq!(names_beside(&picture.path), ["photo.jpg"]);
}

#[test]
fn a_read_only_picture_is_not_replaced() {
    if rustix::process::geteuid().is_root() {
        return;
    }
    let picture = picture();
    fs::set_permissions(&picture.path, fs::Permissions::from_mode(0o444)).expect("mode");
    assert!(rotate_picture(&picture.path, Turn::Left).is_err());
    assert_eq!(fs::read(&picture.path).expect("read"), JPEG);
}
