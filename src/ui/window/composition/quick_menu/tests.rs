// SPDX-License-Identifier: MIT

use std::{fs, path::Path};

use gtk::gdk::{Key, ModifierType};

use super::*;
use crate::{
    test_support::{
        commit_text, gtk_test, present_window,
        widgets::{descendants_of, settle_until},
    },
    ui::{
        keys::{
            Binding, Keymap, Map,
            bindings::{QUICK_MENU, SIDEBAR},
            use_keymap,
        },
        settings::command_name,
    },
};

struct Fixture {
    window: gtk::ApplicationWindow,
    content: WindowContent,
}

fn application() -> gtk::Application {
    let application = gtk::Application::new(None::<&str>, gio::ApplicationFlags::NON_UNIQUE);
    application
        .register(None::<&gio::Cancellable>)
        .expect("test application");
    application
}

fn open(application: &gtk::Application, folder: &Path) -> Fixture {
    let preferences = PreferenceManager::shared();
    let window = gtk::ApplicationWindow::builder()
        .application(application)
        .default_width(1000)
        .default_height(700)
        .build();
    let content = WindowContent::new(&window, &preferences);
    content.bind(&window, &preferences);
    present_window(window.upcast_ref());
    let fixture = Fixture { window, content };
    fixture.go_to(Location::local(folder));
    fixture
}

fn folder_with(names: &[&str]) -> tempfile::TempDir {
    let folder = tempfile::tempdir().expect("fixture folder");
    for name in names {
        fs::write(folder.path().join(name), b"text").expect("fixture file");
    }
    folder
}

impl Fixture {
    fn go_to(&self, location: Location) {
        let browser = self.content.browser.browser();
        browser.navigate(location.clone());
        settle_until(|| {
            browser
                .column_snapshot(0)
                .is_some_and(|column| column.location == location && !column.loading)
        });
        settle_until(|| self.content.browser.item_view_has_focus() || self.is_empty());
    }

    fn is_empty(&self) -> bool {
        let counts = self.content.browser.browser().column_entry_counts(0);
        counts.is_none_or(|counts| counts.total == 0)
    }

    fn select(&self, positions: &[usize]) {
        let [first, others @ ..] = positions else {
            panic!("nothing to select");
        };
        let browser = self.content.browser.browser();
        browser.select(0, *first);
        if let Some(last) = others.last() {
            browser.extend_visual_selection(0, *last, positions);
        }
        settle_until(|| browser.selected_positions(0) == positions);
    }

    fn toggle(&self) {
        gio::prelude::ActionGroupExt::activate_action(&self.window, "quick-menu", None);
    }

    fn layer(&self) -> gtk::Widget {
        descendants_of::<gtk::Box>(self.content.overlay.upcast_ref())
            .into_iter()
            .find(|panel| panel.has_css_class("quick-menu"))
            .and_then(|panel| {
                let mut node = Some(panel.upcast::<gtk::Widget>());
                while let Some(widget) = node {
                    if widget.has_css_class("app-modal-layer") {
                        return Some(widget);
                    }
                    node = widget.parent();
                }
                None
            })
            .expect("the quick menu's layer")
    }

    fn texts(&self, class: &str) -> Vec<String> {
        descendants_of::<gtk::Label>(&self.layer())
            .into_iter()
            .filter(|label| label.has_css_class(class))
            .map(|label| label.text().into())
            .collect()
    }

    fn rows(&self) -> Vec<String> {
        self.texts("quick-menu-label")
    }

    fn field(&self) -> gtk::Entry {
        descendants_of::<gtk::Entry>(&self.layer())
            .into_iter()
            .next()
            .expect("the quick menu's field")
    }

    fn press(&self, key: Key) {
        let controllers = self.layer().observe_controllers();
        let taken = (0..controllers.n_items())
            .filter_map(|index| {
                controllers
                    .item(index)
                    .and_downcast::<gtk::EventControllerKey>()
            })
            .any(|keys| {
                keys.emit_by_name::<bool>("key-pressed", &[&key, &0u32, &ModifierType::empty()])
            });
        assert!(taken, "{key:?} was not used");
    }

    /// Opens the menu on what is found for `text`, with the first row chosen.
    fn find(&self, text: &str) {
        self.toggle();
        commit_text(&self.field(), text);
    }

    /// Every row of the selection's own level.
    fn all_actions(&self) -> Vec<String> {
        self.toggle();
        let wanted = [
            tr("All actions for this file"),
            tr("All actions for this selection"),
        ];
        let index = self
            .rows()
            .iter()
            .position(|row| wanted.contains(row))
            .expect("a row for all actions");
        for _ in 0..index {
            self.press(Key::Down);
        }
        self.press(Key::Right);
        let rows = self.rows();
        self.close();
        rows
    }

    fn close(&self) {
        self.press(Key::Escape);
        settle_until(|| !self.layer().is_visible());
        assert!(!self.layer().is_visible());
    }

    fn first_heading(&self) -> String {
        self.texts("search-results-heading")
            .into_iter()
            .next()
            .expect("a heading")
    }
}

#[test]
fn the_empty_field_offers_the_selection_only_when_there_is_one() {
    gtk_test(
        "ui::window::composition::quick_menu::tests::the_empty_field_offers_the_selection_only_when_there_is_one",
        || {
            let folder = folder_with(&["a.txt", "b.txt"]);
            let fixture = open(&application(), folder.path());
            fixture.toggle();
            let rows = fixture.rows();
            assert!(!rows.contains(&tr("Rename")), "{rows:?}");
            assert!(
                !rows.contains(&tr("All actions for this selection")),
                "{rows:?}"
            );
            // No file has a tag, so there is no row for tags.
            let everything = [tr("Places and drives"), tr("Tools"), tr("Settings")];
            assert!(rows.ends_with(&everything), "{rows:?}");
            fixture.close();

            fixture.select(&[0]);
            fixture.toggle();
            assert_eq!(fixture.first_heading(), "a.txt");
            let rows = fixture.rows();
            let own: Vec<_> = rows
                .iter()
                .take_while(|row| **row != tr("All actions for this file"))
                .collect();
            assert!((1..=3).contains(&own.len()), "{rows:?}");
            assert_eq!(*own[0], tr("Rename"));
            assert!(!rows.contains(&tr("Move to Trash")), "{rows:?}");
            assert!(!rows.contains(&tr("Permanently delete")), "{rows:?}");
            fixture.close();
            fixture.window.destroy();
        },
    );
}

#[test]
fn several_items_offer_what_applies_to_all_of_them() {
    gtk_test(
        "ui::window::composition::quick_menu::tests::several_items_offer_what_applies_to_all_of_them",
        || {
            let folder = folder_with(&["a.txt", "b.txt"]);
            let fixture = open(&application(), folder.path());
            fixture.select(&[0, 1]);
            fixture.toggle();
            assert_ne!(fixture.first_heading(), "a.txt");
            fixture.close();
            let many = fixture.all_actions();
            assert!(many.contains(&tr("Move to…")), "{many:?}");
            assert!(many.contains(&tr("Compress…")), "{many:?}");
            fixture.window.destroy();
        },
    );
}

#[test]
fn a_command_found_by_typing_acts_on_the_selection_it_was_opened_with() {
    gtk_test(
        "ui::window::composition::quick_menu::tests::a_command_found_by_typing_acts_on_the_selection_it_was_opened_with",
        || {
            let folder = folder_with(&["a.txt", "b.txt"]);
            let fixture = open(&application(), folder.path());
            fixture.select(&[1]);
            fixture.find(&tr("Rename"));
            assert_eq!(fixture.rows()[0], tr("Rename"));
            fixture.press(Key::Return);
            let field = || fixture.content.browser.active_rename_field();
            settle_until(|| field().is_some());
            assert_eq!(field().expect("a rename field").text(), "b.txt");
            assert!(!fixture.layer().is_visible());
            fixture.window.destroy();
        },
    );
}

#[test]
fn the_focus_returns_to_the_files_after_a_command_and_after_escape() {
    gtk_test(
        "ui::window::composition::quick_menu::tests::the_focus_returns_to_the_files_after_a_command_and_after_escape",
        || {
            let folder = folder_with(&["a.txt", "b.txt"]);
            let fixture = open(&application(), folder.path());
            let files_have_focus = || fixture.content.browser.item_view_has_focus();
            fixture.select(&[0]);
            fixture.find(&command_name(SIDEBAR));
            assert_eq!(fixture.rows()[0], command_name(SIDEBAR));
            assert!(!files_have_focus());
            fixture.press(Key::Return);
            settle_until(files_have_focus);
            assert!(files_have_focus(), "after a command");

            fixture.toggle();
            assert!(!files_have_focus());
            fixture.close();
            settle_until(files_have_focus);
            assert!(files_have_focus(), "after Escape");
            fixture.window.destroy();
        },
    );
}

#[test]
fn a_switch_flipped_in_one_window_shows_in_the_menu_of_another() {
    gtk_test(
        "ui::window::composition::quick_menu::tests::a_switch_flipped_in_one_window_shows_in_the_menu_of_another",
        || {
            let folder = folder_with(&["a.txt"]);
            let application = application();
            let (first, second) = (
                open(&application, folder.path()),
                open(&application, folder.path()),
            );
            let preferences = PreferenceManager::shared();
            preferences.set_copy_one_at_a_time(false);
            for fixture in [&first, &second] {
                fixture.find("copy one at a time");
                assert_eq!(fixture.texts("quick-menu-value")[0], tr("Off"));
            }
            first.press(Key::Return);
            assert!(preferences.copy_one_at_a_time());
            for fixture in [&first, &second] {
                settle_until(|| fixture.texts("quick-menu-value")[0] == tr("On"));
                assert_eq!(fixture.texts("quick-menu-value")[0], tr("On"));
                assert!(fixture.layer().is_visible());
            }
            first.window.destroy();
            second.window.destroy();
        },
    );
}

#[test]
fn a_setting_without_a_switch_opens_settings_at_its_row() {
    gtk_test(
        "ui::window::composition::quick_menu::tests::a_setting_without_a_switch_opens_settings_at_its_row",
        || {
            let folder = folder_with(&["a.txt"]);
            let fixture = open(&application(), folder.path());
            fixture.find("language");
            assert_eq!(fixture.rows()[0], tr("Language"));
            fixture.press(Key::Return);
            let focused_row = || {
                let mut node = gtk::prelude::RootExt::focus(&fixture.window);
                while let Some(widget) = node {
                    if widget.widget_name() == "settings-search-language" {
                        return true;
                    }
                    node = widget.parent();
                }
                false
            };
            settle_until(focused_row);
            assert!(focused_row(), "the setting's row has no focus");
            fixture.window.destroy();
        },
    );
}

#[test]
fn a_new_key_opens_the_menu_and_the_old_one_no_longer_does() {
    gtk_test(
        "ui::window::composition::quick_menu::tests::a_new_key_opens_the_menu_and_the_old_one_no_longer_does",
        || {
            let folder = folder_with(&["a.txt"]);
            let fixture = open(&application(), folder.path());
            let press = |key: Key| {
                let controllers = fixture.window.observe_controllers();
                (0..controllers.n_items())
                    .filter_map(|index| {
                        controllers
                            .item(index)
                            .and_downcast::<gtk::EventControllerKey>()
                    })
                    .any(|keys| {
                        keys.emit_by_name::<bool>(
                            "key-pressed",
                            &[&key, &0u32, &ModifierType::CONTROL_MASK],
                        )
                    });
            };
            press(Key::j);
            assert!(fixture.layer().is_visible());
            press(Key::j);
            settle_until(|| !fixture.layer().is_visible());

            let rebound =
                Keymap::defaults().with(Map::Default, QUICK_MENU, vec![Binding::ctrl(Key::e)]);
            let _keymap = use_keymap(rebound);
            press(Key::j);
            assert!(!fixture.layer().is_visible());
            press(Key::e);
            assert!(fixture.layer().is_visible());
            fixture.window.destroy();
        },
    );
}
