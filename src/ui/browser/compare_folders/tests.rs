// SPDX-License-Identifier: MIT

use std::{fs, path::Path, rc::Rc};

use super::*;
use crate::{
    adapters::{LocalFileSource, LocalOperationProvider},
    test_support::{
        gtk_test,
        widgets::{descendants_of, settle_until},
    },
    ui::browser::PeekBehavior,
};

fn write(root: &Path, path: &str, contents: &str, age: u64) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().expect("a parent")).expect("folders");
    fs::write(&path, contents).expect("file");
    let modified = std::time::SystemTime::now() - std::time::Duration::from_secs(age);
    fs::File::options()
        .write(true)
        .open(&path)
        .and_then(|file| file.set_modified(modified))
        .expect("date");
}

fn read(root: &Path, path: &str) -> Option<String> {
    fs::read_to_string(root.join(path)).ok()
}

#[test]
fn copying_differences_adds_and_updates_files_in_every_folder_and_deletes_none() {
    gtk_test(
        "ui::browser::compare_folders::tests::copying_differences_adds_and_updates_files_in_every_folder_and_deletes_none",
        || {
            crate::ui::prepare_portal_ui();
            let directory = tempfile::tempdir().expect("folders");
            let (left, right) = (
                directory.path().join("left"),
                directory.path().join("right"),
            );
            write(&left, "new.txt", "new", 10);
            write(&left, "one/two/deep.txt", "newer", 10);
            write(&right, "one/two/deep.txt", "older", 500);
            write(&left, "mine.txt", "stale", 500);
            write(&right, "mine.txt", "fresh", 10);
            write(&right, "extra.txt", "extra", 10);

            let browser = BrowserView::new(Rc::new(LocalFileSource), PeekBehavior::default());
            browser.set_operation_provider(Rc::new(LocalOperationProvider));
            let window = gtk::Window::builder().child(&browser.overlay()).build();
            window.present();
            browser.show_folder_comparison([left.clone(), right.clone()]);
            let overlay = browser.overlay();
            let labelled = |shown: &str| {
                descendants_of::<gtk::Button>(overlay.upcast_ref())
                    .into_iter()
                    .find(|button| {
                        descendants_of::<gtk::Label>(button.upcast_ref())
                            .iter()
                            .any(|label| label.text() == shown)
                    })
            };
            settle_until(|| labelled("Copy Selected").is_some_and(|copy| copy.is_sensitive()));
            let unchosen: Vec<_> = descendants_of::<gtk::CheckButton>(overlay.upcast_ref())
                .into_iter()
                .filter(|check| !check.is_active())
                .filter_map(|check| check.label())
                .collect();
            assert_eq!(
                unchosen,
                ["mine.txt"],
                "a newer file is not replaced unasked"
            );

            labelled("Copy Selected")
                .expect("copy button")
                .emit_clicked();
            settle_until(|| read(&right, "one/two/deep.txt").as_deref() == Some("newer"));
            settle_until(|| browser.state.copy_queue.borrow().running.is_none());

            assert_eq!(read(&right, "new.txt").as_deref(), Some("new"));
            assert_eq!(read(&right, "mine.txt").as_deref(), Some("fresh"));
            assert_eq!(read(&right, "extra.txt").as_deref(), Some("extra"));
            assert_eq!(read(&left, "one/two/deep.txt").as_deref(), Some("newer"));
            window.destroy();
        },
    );
}
