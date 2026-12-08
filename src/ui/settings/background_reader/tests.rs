// SPDX-License-Identifier: MIT

use super::*;
use crate::test_support::gtk_test;
use crate::ui::settings::{meaning_search, picture_text::READER};

/// The confirmation's Cancel and Turn on buttons, in that order.
fn confirmation_buttons(row: &ReaderRow) -> (gtk::Button, gtk::Button) {
    let buttons = row.confirmation.last_child().expect("buttons");
    let cancel = buttons.first_child().and_downcast().expect("cancel");
    let accept = buttons.last_child().and_downcast().expect("turn on");
    (cancel, accept)
}

#[test]
fn it_is_off_by_default_and_turns_on_only_after_the_warning_is_accepted() {
    gtk_test(
        "ui::settings::background_reader::tests::it_is_off_by_default_and_turns_on_only_after_the_warning_is_accepted",
        || {
            let manager = PreferenceManager::shared();
            assert!(!manager.picture_text_search());
            let (_, row) = reader_row(&READER, &manager);
            assert!(!row.toggle.is_sensitive(), "no models were downloaded");
            assert!(row.detail.is_visible());
            assert!(!row.controls.is_visible());

            row.toggle.set_active(true);
            assert!(!row.toggle.is_active());
            assert!(row.confirmation.is_visible());
            assert!(!manager.picture_text_search());
            let (cancel, accept) = confirmation_buttons(&row);
            cancel.emit_clicked();
            assert!(!row.confirmation.is_visible());
            assert!(!manager.picture_text_search());

            row.toggle.set_active(true);
            accept.emit_clicked();
            assert!(manager.picture_text_search());
            assert!(row.toggle.is_active());
            assert!(row.controls.is_visible());

            row.toggle.set_active(false);
            assert!(!manager.picture_text_search());
            assert!(!row.controls.is_visible());
        },
    );
}

#[test]
fn removing_a_folder_updates_the_list_and_the_setting() {
    gtk_test(
        "ui::settings::background_reader::tests::removing_a_folder_updates_the_list_and_the_setting",
        || {
            let manager = PreferenceManager::shared();
            manager
                .set_picture_text_folders(vec!["/srv/Scans".to_owned(), "/srv/Photos".to_owned()]);
            let (_, row) = reader_row(&READER, &manager);
            row.remove_folder("/srv/Scans");
            assert_eq!(manager.picture_text_folders(), vec!["/srv/Photos"]);
            row.remove_folder("/srv/Photos");
            let empty = row
                .folders
                .first_child()
                .and_downcast::<gtk::Label>()
                .expect("empty note");
            assert!(empty.text().starts_with("No folders chosen"));
        },
    );
}

#[test]
fn the_status_line_names_progress_and_why_reading_stopped() {
    let reading = ReaderStatus::Reading(Progress { read: 3, total: 40 });
    assert_eq!(status_text(&READER, &ReaderStatus::Off), "");
    assert_eq!(status_text(&READER, &reading), "Reading pictures: 3 of 40");
    assert_eq!(
        status_text(&READER, &ReaderStatus::Done { items: 40 }),
        "Pictures read: 40"
    );
    assert_eq!(
        status_text(&READER, &ReaderStatus::Unavailable("no sandbox".to_owned())),
        "Reading stopped: no sandbox"
    );
    let meaning = &meaning_search::READER;
    assert_eq!(status_text(meaning, &reading), "Reading files: 3 of 40");
    assert_eq!(
        status_text(meaning, &ReaderStatus::NeedsModels),
        "Download the meaning model above first."
    );
}
