// SPDX-License-Identifier: MIT

use std::{
    os::unix::fs::symlink,
    time::{Duration, SystemTime},
};

use super::*;

struct Pair {
    left: tempfile::TempDir,
    right: tempfile::TempDir,
}

impl Pair {
    fn new() -> Self {
        Self {
            left: tempfile::tempdir().expect("left folder"),
            right: tempfile::tempdir().expect("right folder"),
        }
    }

    fn write(&self, side: Side, path: &str, contents: &str, age: u64) {
        let path = self.folders()[side.index()].join(path);
        fs::create_dir_all(path.parent().expect("a parent")).expect("folders");
        fs::write(&path, contents).expect("file");
        File::options()
            .write(true)
            .open(&path)
            .and_then(|file| file.set_modified(SystemTime::now() - Duration::from_secs(age)))
            .expect("date");
    }

    fn folders(&self) -> [&Path; 2] {
        [self.left.path(), self.right.path()]
    }

    fn compare(&self) -> Report {
        compare(self.folders(), &AtomicBool::new(false), &mut |_| {})
            .expect("readable folders")
            .expect("not cancelled")
    }
}

#[test]
fn only_real_differences_are_listed_with_what_a_copy_would_do() {
    let pair = Pair::new();
    pair.write(Side::Left, "same.txt", "same", 10);
    pair.write(Side::Right, "same.txt", "same", 500);
    pair.write(Side::Left, "deep/changed.txt", "new text", 10);
    pair.write(Side::Right, "deep/changed.txt", "old text", 500);
    pair.write(Side::Left, "folder/inside.txt", "a", 10);
    pair.write(Side::Right, "extra.txt", "b", 10);
    pair.write(Side::Left, "clash", "a file", 10);
    pair.write(Side::Right, "clash/file.txt", "a folder", 10);

    let report = pair.compare();

    let listed: Vec<_> = report
        .differences
        .iter()
        .map(|difference| {
            (
                difference.path.to_str().expect("text"),
                difference.is_directory,
                difference.effect(Side::Left),
                difference.effect(Side::Right),
            )
        })
        .collect();
    assert_eq!(
        listed,
        [
            (
                "deep/changed.txt",
                false,
                Some(Effect::ReplacesOlder),
                Some(Effect::ReplacesNewer)
            ),
            ("extra.txt", false, None, Some(Effect::Adds)),
            ("folder", true, Some(Effect::Adds), None),
        ]
    );
    assert_eq!((report.same, report.clashes), (1, 1));
}

#[test]
fn links_are_compared_by_target_and_not_followed() {
    let pair = Pair::new();
    let [left, right] = pair.folders();
    symlink("/nowhere", left.join("same")).expect("link");
    symlink("/nowhere", right.join("same")).expect("link");
    symlink(left, left.join("loop")).expect("link");
    symlink(right, right.join("loop")).expect("link");
    let report = pair.compare();
    assert_eq!(report.same, 1);
    assert_eq!(report.differences.len(), 1);
    assert_eq!(report.differences[0].path, Path::new("loop"));
}

#[test]
fn a_difference_notices_later_changes_on_either_side() {
    let pair = Pair::new();
    pair.write(Side::Left, "note.txt", "one", 10);
    let difference = pair.compare().differences.remove(0);
    assert!(difference.unchanged(pair.folders()));
    pair.write(Side::Right, "note.txt", "appeared", 0);
    assert!(!difference.unchanged(pair.folders()));
}

#[test]
fn a_folder_overlaps_itself_and_what_is_inside_it() {
    let pair = Pair::new();
    pair.write(Side::Left, "inner/file", "", 0);
    let [left, right] = pair.folders();
    assert!(overlap(left, left));
    assert!(overlap(&left.join("inner"), left));
    assert!(!overlap(left, right));
}
