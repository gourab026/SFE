// SPDX-License-Identifier: MIT

use std::{fs, os::unix::fs::symlink};

use super::*;

#[test]
fn only_files_inside_the_repository_are_found() {
    let directory = tempfile::tempdir().expect("directory");
    let top = directory.path().join("repository");
    fs::create_dir_all(top.join("src")).expect("folders");
    fs::write(top.join("src/app.py"), "").expect("file");
    fs::write(directory.path().join("secret"), "").expect("file");
    symlink("../secret", top.join("outside")).expect("link");
    symlink("..", top.join("up")).expect("link");
    symlink("src/app.py", top.join("inside")).expect("link");

    for file in ["src/app.py", "./src/app.py", "inside"] {
        assert_eq!(find(&top, file), Some(top.join(file)), "{file}");
    }
    let absolute = directory.path().join("secret");
    for file in [
        "",
        "../secret",
        "src/../../secret",
        "outside",
        "up/secret",
        "src",
        "missing.py",
        "/etc/passwd",
        absolute.to_str().expect("text"),
    ] {
        assert_eq!(find(&top, file), None, "{file}");
    }
}

#[test]
fn a_file_written_after_the_scan_is_noticed() {
    let directory = tempfile::tempdir().expect("directory");
    let path = directory.path().join("app.py");
    fs::write(&path, "").expect("file");
    let written = UNIX_EPOCH + Duration::from_secs(1_798_110_000);
    let file = fs::File::options().write(true).open(&path).expect("file");
    file.set_modified(written).expect("time");
    let changed = |files: &[&str], time| {
        let files: Vec<String> = files.iter().map(ToString::to_string).collect();
        changed_since(directory.path(), &files, time)
    };
    assert!(changed(&["missing.py", "app.py"], 1_798_109_999));
    assert!(!changed(&["app.py"], 1_798_110_000));
    assert!(!changed(&["missing.py", "../app.py"], 0));
}
