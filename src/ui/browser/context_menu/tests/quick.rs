// SPDX-License-Identifier: MIT

use super::{menus::MenuSource, *};
use crate::{
    i18n::tr,
    test_support::{gtk_test, present_window, widgets::settle_until},
    ui::{
        browser::{BrowserView, PeekBehavior},
        quick_menu::flat_from_menu,
    },
};

struct Fixture {
    window: gtk::Window,
    view: BrowserView,
}

fn open(location: Location) -> Fixture {
    let view = BrowserView::new(Rc::new(MenuSource), PeekBehavior::default());
    let window = gtk::Window::builder()
        .child(&view.widget())
        .default_width(900)
        .default_height(700)
        .build();
    present_window(&window);
    let browser = view.browser();
    browser.navigate(location.clone());
    let loaded = || {
        browser
            .column_snapshot(0)
            .is_some_and(|column| !column.loading)
    };
    settle_until(|| loaded() && view.item_view_has_focus());
    assert!(loaded(), "{location:?} did not load");
    Fixture { window, view }
}

impl Fixture {
    fn select(&self, count: usize) {
        let browser = self.view.browser();
        let positions: Vec<_> = (0..count).collect();
        match count {
            0 => {}
            1 => browser.select(0, 0),
            _ => browser.extend_visual_selection(0, count - 1, &positions),
        }
    }

    fn item_rows(&self) -> Vec<String> {
        labels(self.view.quick_actions().item_rows())
    }
}

/// Every command, also those in submenus.
fn labels(rows: Vec<crate::ui::quick_menu::MenuRow>) -> Vec<String> {
    flat_from_menu(rows, "")
        .into_iter()
        .map(|row| row.label)
        .collect()
}

fn assert_rows(rows: &[String], offered: &[&str], missing: &[&str]) {
    for label in offered {
        assert!(rows.contains(&tr(label)), "no {label} in {rows:?}");
    }
    for label in missing {
        assert!(!rows.contains(&tr(label)), "{label} in {rows:?}");
    }
}

#[test]
fn the_selection_decides_which_commands_are_offered() {
    gtk_test(
        "ui::browser::context_menu::tests::quick::the_selection_decides_which_commands_are_offered",
        || {
            let fixture = open(Location::local("/fixture"));
            fixture.select(0);
            let none = fixture.view.quick_actions();
            assert_eq!(none.selection(), None);
            assert!(none.item_rows().is_empty());
            assert_rows(
                &labels(none.folder_rows()),
                &[
                    "New Folder",
                    "Select All",
                    "Select by Pattern…",
                    "Disk Usage…",
                ],
                &["Rename", "Compare with the Other Half…"],
            );

            fixture.select(1);
            let name = fixture.view.browser().selected_entries()[0]
                .display_name
                .clone();
            assert_eq!(fixture.view.quick_actions().selection(), Some(name));
            assert_rows(
                &fixture.item_rows(),
                &["Rename", "Copy", "Move to…", "Move to Trash"],
                &["Restore"],
            );

            fixture.select(2);
            assert_rows(
                &fixture.item_rows(),
                &["Copy", "Move to…", "Compress…", "Move to Trash"],
                &["Restore items"],
            );
            fixture.window.destroy();
        },
    );
}

#[test]
fn trash_offers_restoring_instead_of_edits() {
    gtk_test(
        "ui::browser::context_menu::tests::quick::trash_offers_restoring_instead_of_edits",
        || {
            let fixture = open(Location::uri("trash:///"));
            fixture.select(1);
            assert_rows(
                &fixture.item_rows(),
                &["Restore"],
                &["Rename", "Compress…", "Move to Trash"],
            );
            assert_rows(
                &labels(fixture.view.quick_actions().folder_rows()),
                &[],
                &["New Folder", "New File", "Paste", "Disk Usage…"],
            );
            fixture.window.destroy();
        },
    );
}

#[test]
fn a_place_that_refuses_deletion_does_not_offer_it() {
    gtk_test(
        "ui::browser::context_menu::tests::quick::a_place_that_refuses_deletion_does_not_offer_it",
        || {
            for (location, offered, missing) in [
                ("trash:///", &["Permanently delete"][..], &[][..]),
                ("trash:///folder", &[], &["Permanently delete"]),
            ] {
                let fixture = open(Location::uri(location));
                fixture.select(1);
                assert_rows(&fixture.item_rows(), offered, missing);
                fixture.window.destroy();
            }
        },
    );
}
