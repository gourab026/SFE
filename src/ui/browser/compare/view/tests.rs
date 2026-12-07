// SPDX-License-Identifier: MIT

use super::*;
use crate::test_support::{gtk_test, widgets::settle_until};

fn sides(directory: &std::path::Path, left: &str, right: &str) -> (Side, Side) {
    let side = |name: &str, text: &str| {
        let path = directory.join(name);
        std::fs::write(&path, text).expect("file");
        Side {
            path,
            name: name.to_owned(),
        }
    };
    (side("old.txt", left), side("new.txt", right))
}

#[test]
fn text_files_show_their_diff_and_identical_files_say_so() {
    gtk_test(
        "ui::browser::compare::view::tests::text_files_show_their_diff_and_identical_files_say_so",
        || {
            let directory = tempfile::tempdir().expect("files");
            let view = CompareView::new();
            let (left, right) = sides(directory.path(), "one\ntwo\n", "one\n2\nthree\n");
            view.start(left, right);
            settle_until(|| view.scroll.is_visible());
            assert_eq!(view.summary.text(), "2 lines added, 1 line removed.");
            let shown = view
                .buffer
                .text(&view.buffer.start_iter(), &view.buffer.end_iter(), false);
            assert!(shown.starts_with("--- old.txt\n+++ new.txt\n"), "{shown}");
            assert!(shown.contains("-two\n+2\n+three\n"), "{shown}");

            let same = CompareView::new();
            let (left, right) = sides(directory.path(), "same\n", "same\n");
            same.start(left, right);
            settle_until(|| same.summary.text() != "Comparing…");
            assert_eq!(same.summary.text(), "The files are identical.");
            assert!(!same.scroll.is_visible());
        },
    );
}
