// SPDX-License-Identifier: MIT

use std::{cell::Cell, rc::Rc, time::Instant};

use super::*;
use crate::test_support::ASYNC_MAIN_CONTEXT_DEFAULT;

fn pump_until(condition: impl Fn() -> bool) {
    let deadline = Instant::now() + std::time::Duration::from_secs(5);
    while !condition() && Instant::now() < deadline {
        glib::MainContext::default().iteration(true);
    }
    assert!(condition(), "timed out");
}

fn measured(path: &Path) -> u64 {
    let answer = Rc::new(Cell::new(None));
    let slot = answer.clone();
    let _measurement = measure(path.to_owned(), move |bytes| slot.set(Some(bytes)));
    pump_until(|| answer.get().is_some());
    answer.get().expect("a total")
}

/// A worker that outlives its test would answer on the thread of the next one.
fn wait_for_workers() {
    pump_until(|| SIZES.with_borrow(|sizes| sizes.running == 0));
}

fn write(path: &Path, bytes: usize) {
    // Not one repeated byte, which some filesystems compress to almost nothing.
    let noise: Vec<u8> = (0..bytes)
        .map(|index| (index * index % 251) as u8)
        .collect();
    fs::write(path, noise).expect("file");
    fs::File::open(path)
        .and_then(|file| file.sync_all())
        .expect("blocks are allocated");
}

fn ended(folder: &Path) -> EndedOperation {
    EndedOperation {
        roots: HashSet::new(),
        folders: HashSet::from([folder.to_owned()]),
        trees: HashSet::new(),
    }
}

#[test]
fn a_total_is_kept_until_its_folder_or_an_operation_inside_it_changes() {
    let _serial = ASYNC_MAIN_CONTEXT_DEFAULT.lock().expect("async test lock");
    let root = tempfile::tempdir().expect("folder");
    let inner = root.path().join("inner");
    fs::create_dir(&inner).expect("subfolder");
    write(&inner.join("one"), 300_000);
    let first = measured(root.path());
    assert!(first >= 300_000);

    // Deeper than the folder's own date can tell.
    write(&inner.join("two"), 300_000);
    assert_eq!(measured(root.path()), first);

    forget_changed(&ended(&inner));
    let second = measured(root.path());
    assert!(second >= first + 300_000, "{first} then {second}");

    write(&root.path().join("three"), 300_000);
    assert!(measured(root.path()) >= second + 300_000);
    wait_for_workers();
}

#[test]
fn a_dropped_measurement_never_answers_and_lets_the_next_one_run() {
    let _serial = ASYNC_MAIN_CONTEXT_DEFAULT.lock().expect("async test lock");
    let root = tempfile::tempdir().expect("folder");
    let answered = Rc::new(Cell::new(false));
    for index in 0..WORKERS + 2 {
        let path = root.path().join(index.to_string());
        fs::create_dir(&path).expect("subfolder");
        let answered = answered.clone();
        drop(measure(path, move |_| answered.set(true)));
    }

    measured(root.path());
    wait_for_workers();

    assert!(!answered.get());
}

#[test]
fn a_link_to_a_folder_has_no_total() {
    let root = tempfile::tempdir().expect("folder");
    let link = root.path().join("link");
    std::os::unix::fs::symlink(root.path(), &link).expect("link");

    assert!(stamp(root.path()).is_some());
    assert!(total(&link, &AtomicBool::new(false)).is_none());
}

#[test]
fn an_operation_affects_the_folders_above_it_and_everything_in_a_merged_one() {
    let ended = EndedOperation {
        roots: HashSet::from(["/home/work/plan.txt".into()]),
        folders: HashSet::new(),
        trees: HashSet::from(["/home/merged".into()]),
    };
    let changed = Changed::new(&ended);

    for (path, affected) in [
        ("/home/work", true),
        ("/home", true),
        ("/home/merged/deep/folder", true),
        ("/home/other", false),
        ("/home/work/drafts", false),
    ] {
        assert_eq!(changed.affects(Path::new(path)), affected, "{path}");
    }
}
