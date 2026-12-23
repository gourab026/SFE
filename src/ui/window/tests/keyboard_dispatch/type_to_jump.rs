// SPDX-License-Identifier: MIT

use super::*;
use crate::ui::preferences::Typing;

const NONE: ModifierType = ModifierType::empty();
const NAMES: [&str; 5] = [
    "alpha.txt",
    "beta one.txt",
    "beta two.txt",
    "gamma.txt",
    "zeta.txt",
];

fn open_names(fixture: &KeyboardFixture) {
    for name in ["a.txt", "b.txt", "c.txt"] {
        std::fs::remove_file(fixture._directory.path().join(name)).expect("remove");
    }
    for name in NAMES {
        std::fs::write(fixture._directory.path().join(name), b"n").expect("fixture file");
    }
    let browser = fixture.view.browser();
    fixture.view.refresh();
    wait_until(|| {
        entry_count(&browser) == NAMES.len()
            && browser
                .entry_at(0, 0)
                .is_some_and(|entry| entry.display_name == NAMES[0])
    });
}

fn select_first(fixture: &KeyboardFixture) {
    fixture.view.browser().select(0, 0);
    focus_files(fixture);
    pump(1100);
}

fn cursor(fixture: &KeyboardFixture) -> String {
    let (_, _, entry) = fixture.view.browser().focused_item().expect("a cursor");
    entry.display_name.clone()
}

fn type_keys(fixture: &KeyboardFixture, keys: &[Key]) {
    for key in keys {
        assert!(fixture.press(*key, NONE), "{key:?}");
    }
}

#[test]
fn typing_goes_to_the_next_name_and_filters_only_when_none_starts_with_it() {
    crate::test_support::gtk_test(
        "ui::window::tests::keyboard_dispatch::type_to_jump::typing_goes_to_the_next_name_and_filters_only_when_none_starts_with_it",
        || {
            let fixture = KeyboardFixture::new();
            let preferences = PreferenceManager::shared();
            preferences.set_typing(Typing::Jump);
            preferences.set_filter_include_subfolders(false);
            open_names(&fixture);
            for mode in [BrowserMode::Columns, BrowserMode::List, BrowserMode::Icons] {
                fixture.view.set_view_mode(mode);
                select_first(&fixture);

                type_keys(&fixture, &[Key::b]);
                assert_eq!(cursor(&fixture), "beta one.txt", "{mode:?}");
                assert_eq!(fixture.selected(), [1], "{mode:?} the name is selected");
                type_keys(&fixture, &[Key::e, Key::t, Key::a, Key::space, Key::t]);
                assert_eq!(cursor(&fixture), "beta two.txt", "{mode:?} letters add up");
                assert!(!fixture.preview.is_open(), "{mode:?} a typed space is text");

                pump(1100);
                type_keys(&fixture, &[Key::b, Key::b]);
                assert_eq!(cursor(&fixture), "beta two.txt", "{mode:?} b walks around");
                assert!(!fixture.view.filter_has_focus(), "{mode:?}");

                select_first(&fixture);
                type_keys(&fixture, &[Key::g, Key::a, Key::x]);
                wait_until(|| fixture.view.filter_has_focus());
                let query = gtk::prelude::RootExt::focus(&fixture.window)
                    .and_then(|focused| focused.ancestor(gtk::Entry::static_type()))
                    .and_downcast::<gtk::Entry>()
                    .expect("filter entry")
                    .text();
                assert_eq!(query, "gax", "{mode:?} nothing typed is lost");
                assert!(fixture.view.dismiss_focused_filter());
            }
        },
    );
}
