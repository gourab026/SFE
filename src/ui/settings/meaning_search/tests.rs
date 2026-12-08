// SPDX-License-Identifier: MIT

use gtk::prelude::*;

use super::*;
use crate::test_support::gtk_test;

#[test]
fn search_by_meaning_is_off_by_default_and_findable_in_settings_search() {
    gtk_test(
        "ui::settings::meaning_search::tests::search_by_meaning_is_off_by_default_and_findable_in_settings_search",
        || {
            let manager = PreferenceManager::shared();
            assert!(!manager.meaning_search());
            let group = gtk::Box::new(gtk::Orientation::Vertical, 0);
            append_meaning_search(&group, &manager);
            let names: Vec<_> =
                std::iter::successors(group.first_child(), gtk::Widget::next_sibling)
                    .map(|row| row.widget_name().to_string())
                    .filter(|name| name.starts_with("settings-search-"))
                    .collect();
            assert_eq!(
                names,
                [
                    "settings-search-meaning-model",
                    "settings-search-meaning-search"
                ]
            );
        },
    );
}
