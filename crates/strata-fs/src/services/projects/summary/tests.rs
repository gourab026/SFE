// SPDX-License-Identifier: MIT

use std::os::unix::fs::symlink;

use super::*;

const ANY_TIME: Duration = Duration::from_secs(60);

fn write(path: &Path, bytes: usize) {
    fs::create_dir_all(path.parent().expect("parent")).expect("folder");
    fs::write(path, vec![b'x'; bytes]).expect("file");
}

fn on_disk(path: &Path) -> u64 {
    fs::metadata(path).expect("metadata").blocks() * 512
}

fn summary(roots: &[&Path]) -> Summary {
    let roots: Vec<_> = roots.iter().map(|root| root.to_path_buf()).collect();
    summarize_within(&roots, ANY_TIME, &AtomicBool::new(false)).expect("not cancelled")
}

#[test]
fn types_add_up_to_the_whole_and_generated_folders_stand_apart() {
    let directory = tempfile::tempdir().expect("directory");
    let root = directory.path();
    write(&root.join("art/cover.PSD"), 40_000);
    write(&root.join("art/back.psd"), 40_000);
    write(&root.join("src/main.rs"), 9_000);
    write(&root.join(".env"), 10);
    write(&root.join("notes.final version"), 10);
    write(&root.join(".git/objects/pack"), 50_000);
    write(&root.join("src/target/debug/app"), 50_000);
    let old = fs::File::options()
        .write(true)
        .open(root.join("src/main.rs"))
        .expect("file");
    old.set_modified(SystemTime::now() - LATELY * 2)
        .expect("time");

    let found = summary(&[root]);

    let types: Vec<_> = found
        .types
        .iter()
        .map(|used| (used.extension.as_str(), used.files))
        .collect();
    assert_eq!(types, [("psd", 2), ("rs", 1), ("", 2)]);
    let total: u64 = found.types.iter().map(|used| used.bytes).sum();
    assert_eq!(found.bytes, total);
    assert_eq!((found.files, found.folders), (5, 2));
    assert_eq!(found.changed_lately, 4);
    let days: Vec<_> = found.days.values().copied().collect();
    assert_eq!(days, [1, 4], "by the day of the last change, oldest first");
    let old: Vec<_> = found
        .files_by_day
        .values()
        .next()
        .expect("day")
        .iter()
        .collect();
    assert_eq!(old.len(), 1);
    assert!(old[0].path.ends_with("src/main.rs"));
    assert_eq!(
        found.generated_bytes,
        on_disk(&root.join(".git/objects/pack")) + on_disk(&root.join("src/target/debug/app"))
    );
    assert!(!found.partial);
}

#[test]
fn everything_counts_once_however_the_project_reaches_it() {
    let directory = tempfile::tempdir().expect("directory");
    let (first, second) = (directory.path().join("a"), directory.path().join("b"));
    write(&first.join("inside/photo.raw"), 20_000);
    fs::create_dir(&second).expect("folder");
    fs::hard_link(first.join("inside/photo.raw"), second.join("again.raw")).expect("hard link");
    symlink(&first, second.join("loop")).expect("folder link");
    symlink(first.join("inside/photo.raw"), second.join("link.raw")).expect("file link");
    let alias = directory.path().join("alias");
    symlink(&first, &alias).expect("root link");

    let found = summary(&[
        &first,
        &first.join("inside"),
        &first.join("inside/photo.raw"),
        &alias,
        &second,
        &directory.path().join("missing"),
    ]);

    assert_eq!(found.files, 1);
    assert_eq!(found.bytes, on_disk(&first.join("inside/photo.raw")));
}

#[test]
fn folders_whose_names_start_alike_are_both_measured() {
    let directory = tempfile::tempdir().expect("directory");
    let (site, backup) = (
        directory.path().join("site"),
        directory.path().join("site-old"),
    );
    write(&site.join("a.txt"), 1);
    write(&backup.join("b.txt"), 1);
    assert_eq!(summary(&[&site, &backup]).files, 2);
}

#[test]
fn a_day_with_thousands_of_files_names_only_the_latest() {
    let directory = tempfile::tempdir().expect("directory");
    let now = SystemTime::now();
    for index in 0..FILES_NAMED * 5 {
        let path = directory.path().join(format!("{index:03}.txt"));
        write(&path, 0);
        let file = fs::File::options().write(true).open(&path).expect("file");
        file.set_modified(now - Duration::from_secs(index as u64))
            .expect("time");
    }

    let found = summary(&[directory.path()]);

    assert_eq!(found.days.values().sum::<u64>(), FILES_NAMED as u64 * 5);
    let (_, files) = found.files_by_day.last_key_value().expect("today");
    assert!(files.len() <= FILES_NAMED);
    assert!(files[0].path.ends_with("000.txt"));
}

#[test]
fn a_single_file_is_measured_like_a_folder() {
    let directory = tempfile::tempdir().expect("directory");
    let file = directory.path().join("plan.pdf");
    write(&file, 5_000);
    let found = summary(&[&file]);
    assert_eq!((found.files, found.bytes), (1, on_disk(&file)));
    assert_eq!(found.types[0].extension, "pdf");
}

#[test]
fn running_out_of_time_is_told_and_cancelling_gives_nothing() {
    let directory = tempfile::tempdir().expect("directory");
    write(&directory.path().join("a.txt"), 1);
    let roots = [directory.path().to_path_buf()];
    let late = summarize_within(&roots, Duration::ZERO, &AtomicBool::new(false));
    assert!(late.expect("what was measured").partial);
    assert_eq!(
        summarize_within(&roots, ANY_TIME, &AtomicBool::new(true)),
        None
    );
}
