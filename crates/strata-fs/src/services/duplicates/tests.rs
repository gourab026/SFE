// SPDX-License-Identifier: MIT

use std::path::Path;

use super::*;

fn write(root: &Path, relative: &str, content: &[u8]) -> PathBuf {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().expect("parent")).expect("folders");
    fs::write(&path, content).expect("file");
    path
}

fn scan_all(root: &Path) -> Report {
    scan(root, &AtomicBool::new(false), &mut |_| {}).expect("not cancelled")
}

fn grouped_names(report: &Report, root: &Path) -> Vec<Vec<String>> {
    report
        .groups
        .iter()
        .map(|group| {
            group
                .copies
                .iter()
                .map(|copy| {
                    copy.path
                        .strip_prefix(root)
                        .expect("inside")
                        .display()
                        .to_string()
                })
                .collect()
        })
        .collect()
}

#[test]
fn groups_only_identical_content_and_ranks_by_wasted_space() {
    let directory = tempfile::tempdir().expect("scan root");
    let root = directory.path();
    let big: Vec<u8> = (0..200_000u32).map(|index| (index % 251) as u8).collect();
    let mut big_tail = big.clone();
    *big_tail.last_mut().expect("byte") ^= 1;
    write(root, "a/photo.jpg", &big);
    write(root, "b/photo copy.jpg", &big);
    write(root, "b/photo edited.jpg", &big_tail);
    write(root, "notes.txt", b"same words");
    write(root, "c/notes-2.txt", b"same words");
    write(root, "c/other.txt", b"different!");
    write(root, "empty-1", b"");
    write(root, "empty-2", b"");
    write(root, ".hidden/notes.txt", b"same words");
    write(root, ".notes.txt", b"same words");
    std::os::unix::fs::symlink(root.join("notes.txt"), root.join("link.txt")).expect("link");
    fs::hard_link(root.join("c/other.txt"), root.join("other-hardlink.txt")).expect("hard link");

    let report = scan_all(root);
    assert_eq!(
        grouped_names(&report, root),
        [
            vec!["a/photo.jpg".to_owned(), "b/photo copy.jpg".to_owned()],
            vec!["c/notes-2.txt".to_owned(), "notes.txt".to_owned()],
        ],
        "an edited tail, hidden files, links, a hard link to one file and empty files never pair"
    );
    assert_eq!(report.groups[0].wasted(), 200_000);
    assert!(!report.truncated);
    assert_eq!(report.unreadable, 0);
}

#[test]
fn cancelling_stops_the_scan_and_progress_reports_both_stages() {
    let directory = tempfile::tempdir().expect("scan root");
    write(directory.path(), "one", b"x");
    write(directory.path(), "two", b"x");

    let cancelled = AtomicBool::new(true);
    assert!(scan(directory.path(), &cancelled, &mut |_| {}).is_none());

    let mut seen = Vec::new();
    scan(directory.path(), &AtomicBool::new(false), &mut |step| {
        seen.push(step)
    })
    .expect("scan");
    assert!(seen.contains(&Progress::Listing { files: 2 }));
    assert_eq!(
        seen.last(),
        Some(&Progress::Comparing { done: 2, total: 2 })
    );
}

#[test]
fn a_group_can_never_lose_every_copy_and_changed_copies_are_noticed() {
    let directory = tempfile::tempdir().expect("scan root");
    let root = directory.path();
    let first = write(root, "first", b"twin");
    let second = write(root, "second", b"twin");
    let report = scan_all(root);

    for (chosen, every) in [
        (vec![], false),
        (vec![first.clone()], false),
        (vec![first.clone(), second.clone()], true),
    ] {
        let chosen: HashSet<PathBuf> = chosen.into_iter().collect();
        assert_eq!(
            takes_every_copy(&report.groups, &chosen),
            every,
            "{chosen:?}"
        );
    }

    let copies = &report.groups[0].copies;
    assert!(copies.iter().all(Copy::unchanged));
    fs::write(&second, b"edit").expect("same size, new content");
    let newer = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    File::options()
        .write(true)
        .open(&second)
        .expect("open")
        .set_modified(newer)
        .expect("mtime");
    assert!(
        !copies[1].unchanged(),
        "a rewritten copy is no longer the scanned one"
    );
    fs::remove_file(&first).expect("remove");
    assert!(!copies[0].unchanged(), "a removed copy is no longer there");
}
