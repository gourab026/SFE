// SPDX-License-Identifier: MIT

use std::time::Instant;

use super::*;
use crate::test_support::gtk_test;

fn wait_until(condition: impl Fn() -> bool, waiting_for: &str) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !condition() {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {waiting_for}"
        );
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn a_count_ends_with_saved_numbers_and_a_released_drive_stops_it() {
    gtk_test(
        "ui::drive_summary::tests::a_count_ends_with_saved_numbers_and_a_released_drive_stops_it",
        || {
            let drive_folder = tempfile::tempdir().expect("drive");
            let root = drive_folder.path().to_path_buf();
            std::fs::create_dir(root.join("Work")).expect("folder");
            std::fs::write(root.join("Work/plan.txt"), "plan").expect("file");
            look_up(root.clone());
            wait_until(|| mounted(&root).is_some(), "the drive's free space");
            let counts = || drive(&root).map_or(0, |drive| drive.counts.len());

            count(root.clone());
            assert_eq!(counting().as_deref(), Some(root.as_path()));
            count(root.join("Work"));
            assert_eq!(counting(), Some(root.clone()), "one count at a time");
            release(&root.join("Work"));
            assert!(counting().is_some(), "another drive was released");
            release(&root);
            assert_eq!(counting(), None);

            count(root.clone());
            wait_until(|| counting().is_none(), "the count to end");
            assert_eq!(counts(), 1);
            assert!(!has_failed(&root));

            let missing = root.join("missing");
            count(missing.clone());
            wait_until(|| counting().is_none(), "the failed count to end");
            assert!(has_failed(&missing));
        },
    );
}

#[test]
fn cleaned_files_no_longer_count_as_unused() {
    gtk_test(
        "ui::drive_summary::tests::cleaned_files_no_longer_count_as_unused",
        || {
            let unused = || clean_up().map(|found| found.bytes);
            note_clean_up(500);
            wait_until(|| unused() == Some(500), "the look's result");
            note_cleaned(200);
            wait_until(|| unused() == Some(300), "what is left");
        },
    );
}
