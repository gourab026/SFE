// SPDX-License-Identifier: MIT

use std::time::Duration;

use super::*;
use crate::test_support::gtk_test;

fn settle_until(done: impl Fn() -> bool) {
    let context = gtk::glib::MainContext::default();
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !done() && std::time::Instant::now() < deadline {
        crate::storage::writer::settle();
        context.iteration(false);
    }
}

fn sample_font() -> Vec<u8> {
    std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/data/fonts/RedHatText[wght].ttf"
    ))
    .expect("bundled sample font")
}

fn remove_first(row: &FontFiles, expected_status: &str) {
    let font = row.fonts.borrow()[0].clone();
    row.remove(font);
    settle_until(|| row.status.text() == expected_status);
    assert_eq!(row.status.text(), expected_status);
}

#[test]
fn removing_the_last_file_of_the_chosen_font_resets_the_interface_font() {
    gtk_test(
        "ui::settings::theme::font_files::tests::removing_the_last_file_of_the_chosen_font_resets_the_interface_font",
        || {
            let root = tempfile::tempdir().expect("fonts");
            let source = tempfile::tempdir().expect("source");
            let chosen = source.path().join("Red Hat Text.ttf");
            std::fs::write(&chosen, sample_font()).expect("write font");
            let preferences = PreferenceManager::shared();
            preferences.set_interface_font(Some("Red Hat Text".to_owned()));
            let group = gtk::Box::new(gtk::Orientation::Vertical, 0);
            let row = font_files_row(&group, &preferences, root.path().to_path_buf());

            row.add(chosen);
            let added = "Added Red Hat Text. Restart SFE to use it.";
            settle_until(|| row.status.text() == added && row.fonts.borrow().len() == 1);
            assert_eq!(row.status.text(), added);
            assert!(row.list.first_child().is_some());

            std::fs::write(root.path().join("copy.ttf"), sample_font()).expect("second copy");
            row.reload();
            settle_until(|| row.fonts.borrow().len() == 2);

            remove_first(&row, "Removed Red Hat Text.");
            assert_eq!(
                preferences.interface_font().as_deref(),
                Some("Red Hat Text"),
                "another file still provides the family"
            );
            settle_until(|| row.fonts.borrow().len() == 1);

            remove_first(
                &row,
                "Removed Red Hat Text. The interface font is back to the default.",
            );
            assert_eq!(preferences.interface_font(), None);
            settle_until(|| row.fonts.borrow().is_empty());
            assert!(!row.list.is_visible());
        },
    );
}
