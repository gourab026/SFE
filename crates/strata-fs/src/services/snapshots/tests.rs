// SPDX-License-Identifier: MIT

use std::time::{Duration, UNIX_EPOCH};

use super::*;

fn write(path: &Path, contents: &str, modified: u64) {
    fs::create_dir_all(path.parent().expect("parent")).expect("folder");
    fs::write(path, contents).expect("file");
    fs::File::options()
        .write(true)
        .open(path)
        .and_then(|file| file.set_modified(UNIX_EPOCH + Duration::from_secs(modified)))
        .expect("date");
}

fn names(found: &Found) -> Vec<&str> {
    found
        .versions
        .iter()
        .filter_map(|version| version.snapshot.to_str())
        .collect()
}

#[test]
fn each_changed_version_is_listed_once_newest_first() {
    for layout in ["snapper", "plain", "zfs"] {
        let root = tempfile::tempdir().expect("root");
        let of = |number: u32| match layout {
            "snapper" => root.path().join(format!(".snapshots/{number}/snapshot")),
            "plain" => root.path().join(format!(".snapshots/{number}")),
            _ => root.path().join(format!(".zfs/snapshot/{number}")),
        };
        let file = "work/plan.txt";
        write(&of(8).join(file), "one", 100);
        write(&of(9).join(file), "three", 300);
        write(&of(10).join(file), "three", 300);
        write(&of(11).join(file), "now", 400);
        write(&of(12).join("work/other.txt"), "x", 500);
        let current = root.path().join(file);
        write(&current, "now", 400);

        let found = versions_of(&current);
        assert_eq!(names(&found), ["10", "8"], "{layout}");
        assert_eq!(found.versions[1].path, of(8).join(file), "{layout}");
        assert!(!found.denied);
        assert_eq!(versions_of(&root.path().join("work")).versions.len(), 5);
        assert!(may_have_versions(&current));
    }
}

#[test]
fn a_file_without_snapshots_or_of_another_kind_has_no_versions() {
    let root = tempfile::tempdir().expect("root");
    let file = root.path().join("plan");
    write(&file, "now", 400);
    assert_eq!(versions_of(&file), Found::default());
    fs::create_dir_all(root.path().join(".snapshots/1/plan")).expect("folder");
    assert_eq!(versions_of(&file), Found::default());
}
