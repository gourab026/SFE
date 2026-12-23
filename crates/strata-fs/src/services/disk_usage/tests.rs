// SPDX-License-Identifier: MIT

use std::{fs::File, io::Write, os::unix::fs::symlink, path::PathBuf};

use super::*;

const MIB: usize = 1024 * 1024;

fn write(path: PathBuf, bytes: usize) {
    let mut file = File::create(path).expect("file");
    // Not zeros, which some filesystems store without allocating anything.
    let noise: Vec<u8> = (0..bytes).map(|index| (index * 31 % 251) as u8).collect();
    file.write_all(&noise).expect("contents");
    file.sync_all().expect("blocks are allocated");
}

fn scanned(root: &Path) -> Report {
    scan(root, &AtomicBool::new(false), &mut |_| {})
        .expect("a readable folder")
        .expect("not cancelled")
}

#[test]
fn folders_add_up_and_list_their_large_items_first() {
    let root = tempfile::tempdir().expect("folder");
    let videos = root.path().join("videos");
    fs::create_dir(&videos).expect("subfolder");
    write(videos.join("long.mkv"), 3 * MIB);
    write(root.path().join("disk.iso"), 2 * MIB);
    write(root.path().join("note.txt"), 10);

    let report = scanned(root.path());

    let names: Vec<_> = report
        .root
        .items
        .iter()
        .map(|item| shown_name(&item.name))
        .collect();
    assert_eq!(names, ["videos", "disk.iso"]);
    assert_eq!(report.root.smaller.count, 1);
    assert_eq!(report.files, 3);
    let inside: u64 = report.root.items.iter().map(|item| item.bytes).sum();
    assert!(report.root.bytes >= inside + report.root.smaller.bytes);
    let folder = report.root.at(&["videos".into()]).expect("a listed folder");
    assert_eq!(folder.items[0].name, "long.mkv");
    assert_eq!(report.root.at(&["disk.iso".into()]), None);
}

#[test]
fn links_and_sparse_files_count_only_what_they_take() {
    let root = tempfile::tempdir().expect("folder");
    let outside = tempfile::tempdir().expect("outside");
    write(outside.path().join("elsewhere.bin"), 4 * MIB);
    write(root.path().join("one.bin"), 2 * MIB);
    fs::hard_link(root.path().join("one.bin"), root.path().join("two.bin")).expect("hard link");
    symlink(outside.path(), root.path().join("link")).expect("symbolic link");
    File::create(root.path().join("sparse.img"))
        .and_then(|file| file.set_len(1 << 40))
        .expect("sparse file");

    let report = scanned(root.path());

    assert_eq!(report.root.items.len(), 1);
    assert!(report.root.bytes < 3 * MIB as u64, "{}", report.root.bytes);
}

#[test]
fn a_cancelled_scan_reports_nothing_and_a_missing_folder_is_an_error() {
    let root = tempfile::tempdir().expect("folder");
    write(root.path().join("one.txt"), 1);
    assert_eq!(
        scan(root.path(), &AtomicBool::new(true), &mut |_| {}).expect("readable"),
        None
    );
    assert!(
        scan(
            &root.path().join("gone"),
            &AtomicBool::new(false),
            &mut |_| {}
        )
        .is_err()
    );
}
