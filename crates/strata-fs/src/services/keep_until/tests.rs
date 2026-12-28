// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn only_unchanged_files_whose_time_is_up_are_due() {
    let folder = tempfile::tempdir().expect("folder");
    let drive = folder.path().join("drive");
    fs::create_dir(&drive).expect("drive");
    let mut list = KeepList::default();
    let mut paths = Vec::new();
    for (name, until) in [
        ("due.iso", 100),
        ("edited.txt", 100),
        ("replaced.txt", 100),
        ("deleted.txt", 100),
        ("later.iso", 500),
        ("drive/away.iso", 100),
    ] {
        let path = folder.path().join(name);
        fs::write(&path, "contents").expect("file");
        assert!(list.add(&path, until), "{name}");
        paths.push(path);
    }
    fs::write(&paths[1], "more contents").expect("edit");
    fs::write(folder.path().join("new"), "contents").expect("file");
    fs::rename(folder.path().join("new"), &paths[2]).expect("replace");
    fs::remove_file(&paths[3]).expect("delete");
    let unplugged = folder.path().join("unplugged");
    fs::rename(&drive, &unplugged).expect("unplug");

    assert!(!list.is_due(99));
    assert!(list.is_due(100));
    assert_eq!(list.take_due(100), [paths[0].to_str().expect("path")]);
    assert!(list.has(&paths[4]) && list.has(&paths[5]));
    assert!(!paths[..4].iter().any(|path| list.has(path)));

    fs::rename(&unplugged, &drive).expect("plug in");
    assert_eq!(list.take_due(100), [paths[5].to_str().expect("path")]);
}

#[test]
fn folders_links_and_unmarked_files_are_never_due() {
    let folder = tempfile::tempdir().expect("folder");
    let file = folder.path().join("a.txt");
    let link = folder.path().join("link");
    fs::write(&file, "a").expect("file");
    std::os::unix::fs::symlink(&file, &link).expect("link");
    let mut list = KeepList::default();
    assert!(!list.add(folder.path(), 0));
    assert!(!list.add(&link, 0));
    assert!(list.add(&file, 0));
    assert!(list.remove(&file));
    assert!(list.take_due(1).is_empty());
}
