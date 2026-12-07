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

fn stylesheet() -> Option<String> {
    std::fs::read_to_string(
        gtk::glib::user_config_dir()
            .join(strata_core::product::DIR_NAME)
            .join("style.css"),
    )
    .ok()
}

#[test]
fn imported_css_is_written_only_after_apply() {
    gtk_test(
        "ui::settings::theme::custom_css::tests::imported_css_is_written_only_after_apply",
        || {
            let themes = ThemeManager::shared();
            let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
            let row = custom_css_row(&content, &themes);
            let css = (1..=20)
                .map(|line| format!(".rule-{line} {{ opacity: 1; }}"))
                .collect::<Vec<_>>()
                .join("\n");

            row.ask("mine.css", css.clone());
            assert!(row.confirm.reveals_child());
            assert!(row.question.text().contains("mine.css"));
            assert_eq!(
                row.preview.text(),
                css,
                "the whole file is shown before Apply"
            );
            row.close_confirm();
            crate::storage::writer::settle();
            assert_eq!(stylesheet(), None, "cancel writes nothing");

            row.ask("mine.css", css.clone());
            row.apply();
            settle_until(|| row.status.is_visible());
            assert_eq!(stylesheet().as_deref(), Some(css.as_str()));
            assert_eq!(row.status.text(), "Custom CSS applied.");
            row.apply();
            assert!(
                !row.confirm.reveals_child(),
                "a second Apply has nothing to write"
            );
        },
    );
}
