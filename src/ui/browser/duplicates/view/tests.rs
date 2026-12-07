// SPDX-License-Identifier: MIT

use std::cell::RefCell;

use super::*;
use crate::test_support::{
    gtk_test,
    widgets::{descendants_of, settle_until},
};

fn check(view: &DuplicatesView, shown: &str) -> gtk::CheckButton {
    descendants_of::<gtk::CheckButton>(view.widget.upcast_ref())
        .into_iter()
        .find(|check| check.label().as_deref() == Some(shown))
        .unwrap_or_else(|| panic!("no copy shown as {shown}"))
}

fn confirmed(view: &Rc<DuplicatesView>) -> Vec<PathBuf> {
    let received = Rc::new(RefCell::new(None));
    let sink = received.clone();
    view.confirm(move |paths| {
        sink.replace(Some(paths));
    });
    settle_until(|| received.borrow().is_some());
    received.take().expect("confirmation finished")
}

#[test]
fn choosing_copies_never_takes_a_whole_set_and_skips_files_changed_since_the_scan() {
    gtk_test(
        "ui::browser::duplicates::view::tests::choosing_copies_never_takes_a_whole_set_and_skips_files_changed_since_the_scan",
        || {
            let directory = tempfile::tempdir().expect("scan root");
            let root = directory.path().to_path_buf();
            std::fs::write(root.join("a.txt"), "twin").expect("file");
            std::fs::create_dir(root.join("copies")).expect("folder");
            std::fs::write(root.join("copies/b.txt"), "twin").expect("file");
            std::fs::write(root.join("lonely.txt"), "solo").expect("file");

            let view = DuplicatesView::new(root.clone(), gtk::Button::new());
            view.start();
            settle_until(|| !view.groups.borrow().is_empty());
            assert!(
                view.status.text().starts_with("1 set of identical files"),
                "{}",
                view.status.text()
            );
            assert_eq!(
                descendants_of::<gtk::CheckButton>(view.widget.upcast_ref()).len(),
                2
            );

            let first = check(&view, "a.txt");
            let second = check(&view, "copies/b.txt");
            assert!(!view.trash.is_sensitive(), "nothing is chosen at first");
            first.set_active(true);
            second.set_active(true);
            assert!(!view.trash.is_sensitive());
            assert_eq!(view.reason.text(), "Keep at least one copy of every file.");
            second.set_active(false);
            assert!(view.trash.is_sensitive());
            assert!(view.reason.text().is_empty());

            assert_eq!(confirmed(&view), [root.join("a.txt")]);
            std::fs::write(root.join("copies/b.txt"), "edited and longer")
                .expect("edit the kept copy");
            assert!(
                confirmed(&view).is_empty(),
                "the kept copy changed, so nothing goes"
            );
            assert_eq!(
                view.reason.text(),
                "Some files changed since the search and were left alone."
            );
        },
    );
}

#[test]
fn stopping_ends_the_scan_without_listing_anything() {
    gtk_test(
        "ui::browser::duplicates::view::tests::stopping_ends_the_scan_without_listing_anything",
        || {
            let directory = tempfile::tempdir().expect("scan root");
            std::fs::write(directory.path().join("one"), "x").expect("file");
            std::fs::write(directory.path().join("two"), "x").expect("file");
            let view = DuplicatesView::new(directory.path().to_path_buf(), gtk::Button::new());
            view.stop();
            view.start();
            let started = std::time::Instant::now();
            settle_until(|| started.elapsed() > std::time::Duration::from_millis(500));
            assert!(view.groups.borrow().is_empty());
            assert_eq!(view.status.text(), "Looking for files…");
        },
    );
}
