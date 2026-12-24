// SPDX-License-Identifier: MIT

use super::super::append_text_size_option;
use super::*;
use crate::{
    test_support::gtk_test,
    ui::preferences::{TextSize, config_directory},
};

struct TextRow {
    window: gtk::Window,
    control: gtk::Widget,
    value: gtk::Label,
    note: gtk::Label,
}

impl TextRow {
    fn new(preferences: &std::rc::Rc<PreferenceManager>) -> Self {
        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        append_text_size_option(&content, preferences);
        let window = gtk::Window::builder().child(&content).build();
        window.present();
        let row = content
            .last_child()
            .and_then(|group| group.last_child())
            .expect("text size row");
        let copy = row.first_child().expect("row text");
        let next_label = |widget: &gtk::Widget| {
            widget
                .next_sibling()
                .and_downcast::<gtk::Label>()
                .expect("label of the lock")
        };
        Self {
            window,
            control: row.last_child().expect("stepper"),
            value: next_label(&copy),
            note: next_label(&copy.first_child().expect("row title")),
        }
    }
}

fn saved_settings() -> String {
    crate::storage::writer::settle();
    let settings = std::fs::read_to_string(config_directory().join("settings.toml"));
    settings
        .expect("saved settings")
        .lines()
        .filter(|line| !line.starts_with("theme ="))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_locked_row_tells_the_saved_choice_and_never_writes_what_the_theme_draws() {
    gtk_test(
        "ui::settings::theme::look_lock::tests::a_locked_row_tells_the_saved_choice_and_never_writes_what_the_theme_draws",
        || {
            let preferences = PreferenceManager::shared();
            let themes = ThemeManager::shared();
            themes.select_theme("tokyo-night");
            preferences.set_text_size(TextSize::new(17));
            let saved = saved_settings();
            let rows = [TextRow::new(&preferences), TextRow::new(&preferences)];
            assert!(rows.iter().all(|row| row.control.is_visible()));
            assert!(rows.iter().all(|row| !row.value.is_visible()));

            themes.select_theme("8bit-dark");
            for row in &rows {
                assert!(!row.control.is_visible());
                assert_eq!(row.value.text(), "13");
                assert!(row.note.is_visible());
                assert!(row.note.text().contains("8-bit Dark"));
                assert!(row.note.text().contains("17"), "{}", row.note.text());
            }
            assert_eq!(saved_settings(), saved);
            let opened_while_locked = TextRow::new(&preferences);
            assert!(!opened_while_locked.control.is_visible());

            // Pixel keeps the user's own text size.
            themes.select_theme("pixel-dark");
            for row in rows.iter().chain([&opened_while_locked]) {
                assert!(row.control.is_visible());
                assert!(!row.value.is_visible() && !row.note.is_visible());
            }
            assert_eq!(preferences.text_size(), TextSize::new(17));
            assert_eq!(saved_settings(), saved);
            for row in rows.into_iter().chain([opened_while_locked]) {
                row.window.destroy();
            }
        },
    );
}

#[test]
fn the_bundled_pixel_font_is_only_offered_once_the_user_has_it() {
    gtk_test(
        "ui::settings::theme::look_lock::tests::the_bundled_pixel_font_is_only_offered_once_the_user_has_it",
        || {
            let preferences = PreferenceManager::shared();
            assert!(offers_family("JetBrains Mono", &preferences));
            assert!(!offers_family(EIGHT_BIT_FAMILY, &preferences));
            preferences.set_interface_font(Some(EIGHT_BIT_FAMILY.to_owned()));
            assert!(offers_family(EIGHT_BIT_FAMILY, &preferences));
        },
    );
}
