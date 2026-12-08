// SPDX-License-Identifier: MIT

use std::os::unix::fs::{PermissionsExt, symlink};

use super::*;

fn mode(path: &Path) -> u32 {
    fs::metadata(path).expect("metadata").permissions().mode() & 0o777
}

#[test]
fn the_index_is_private_and_deleting_it_removes_its_folder() {
    let home = tempfile::tempdir().expect("home");
    let index = PrivateIndex::new(home.path().join("cache/sfe/thing/index.bin"));

    index.write(b"stored").expect("write");
    let _lock = index.try_lock_reading().expect("lock");
    assert_eq!(mode(index.path()), 0o600);
    let folder = index.path().parent().expect("folder");
    assert_eq!(mode(folder), 0o700);
    assert_eq!(index.read(1024).as_deref(), Some(&b"stored"[..]));
    assert_eq!(index.read(3), None, "past the size cap");

    index.delete().expect("delete");
    assert!(!folder.exists());
    index.delete().expect("deleting twice is fine");
}

#[test]
fn only_one_holder_reads_at_a_time() {
    let home = tempfile::tempdir().expect("home");
    let index = PrivateIndex::new(home.path().join("thing/index.bin"));
    let held = index.try_lock_reading().expect("first").expect("free");
    assert!(index.try_lock_reading().expect("second").is_none());
    drop(held);
    assert!(index.try_lock_reading().expect("third").is_some());
}

#[test]
fn the_walk_skips_hidden_folders_links_and_what_it_does_not_accept() {
    let root = tempfile::tempdir().expect("root");
    let root = root.path();
    fs::create_dir_all(root.join("a/b")).expect("folders");
    fs::create_dir_all(root.join(".hidden")).expect("hidden");
    fs::write(root.join("a/keep.txt"), b"x").expect("keep");
    fs::write(root.join("a/b/deep.txt"), b"x").expect("deep");
    fs::write(root.join("a/skip.bin"), b"x").expect("skip");
    fs::write(root.join(".hidden/secret.txt"), b"x").expect("secret");
    symlink(root.join("a/keep.txt"), root.join("link.txt")).expect("link");

    let accept = |path: &Path, _size: u64| has_extension(path, &["txt"]);
    let walk = |max_files, max_depth| Walk {
        accept: &accept,
        max_files,
        max_depth,
    };
    let stop = AtomicBool::new(false);
    let names = |found: Vec<Found>| {
        let mut names: Vec<_> = found
            .into_iter()
            .map(|file| file.path.strip_prefix(root).expect("inside").to_owned())
            .collect();
        names.sort();
        names
    };

    let all = find_files(&[root.to_owned()], &stop, &walk(10, 8));
    assert_eq!(
        names(all),
        [PathBuf::from("a/b/deep.txt"), PathBuf::from("a/keep.txt")]
    );
    let shallow = find_files(&[root.to_owned()], &stop, &walk(10, 1));
    assert_eq!(names(shallow), [PathBuf::from("a/keep.txt")]);
    assert_eq!(find_files(&[root.to_owned()], &stop, &walk(1, 8)).len(), 1);

    stop.store(true, Ordering::Relaxed);
    assert!(find_files(&[root.to_owned()], &stop, &walk(10, 8)).is_empty());
}
