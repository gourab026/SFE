// SPDX-License-Identifier: MIT

use std::time::{Duration, Instant};

use gtk::prelude::*;

use super::super::{SidebarView, browser_for_window, build_sidebar, pinned_drop::PinPlace};
use crate::{
    model::Location,
    test_support::{gtk_test, save_pins, saved_pins},
    ui::preferences::PreferenceManager,
};

fn wait_until(condition: impl Fn() -> bool, waiting_for: &str) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !condition() {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {waiting_for}"
        );
        gtk::glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn pin(name: &str) -> (Location, String) {
    (Location::local(format!("/pinned/{name}")), name.to_owned())
}

/// A sidebar in a window with "Invoices", "Photos" and "School" pinned.
fn with_sidebar(test: impl FnOnce(&SidebarView)) {
    PreferenceManager::seed_saved_preferences_for_test();
    let preferences = PreferenceManager::shared();
    preferences.edit_sidebar_sections(|sections| sections.0.clear());
    preferences.set_sidebar_pinned_collapsed(false);
    save_pins(&["Invoices", "Photos", "School"].map(pin));
    let view = browser_for_window();
    let sidebar = build_sidebar(view.clone(), preferences, false);
    let window = gtk::Window::builder().child(&sidebar.widget).build();
    window.present();
    test(&sidebar);
    view.browser().clear_observer();
    sidebar.disconnect();
    window.destroy();
}

/// The headings the user made with the folders under each, then Pinned's.
fn shown(sidebar: &SidebarView) -> Vec<(String, Vec<String>)> {
    let state = &sidebar.state;
    let pins = state.listed_pins();
    let under = |section: Option<u32>| {
        pins.iter()
            .filter(|pin| pin.section == section)
            .map(|pin| pin.name.clone())
            .collect::<Vec<_>>()
    };
    let own: Vec<_> = state
        .own_sections
        .borrow()
        .iter()
        .map(|(id, section)| (section.header.title.text().to_string(), under(Some(*id))))
        .collect();
    own.into_iter()
        .chain([("Pinned".to_owned(), under(None))])
        .collect()
}

fn section(name: &str, folders: &[&str]) -> (String, Vec<String>) {
    let folders = folders.iter().map(|folder| (*folder).to_owned()).collect();
    (name.to_owned(), folders)
}

fn field(sidebar: &SidebarView) -> Option<gtk::Entry> {
    let draft = sidebar.state.section_draft.borrow();
    draft.as_ref().and_then(|draft| draft.field.clone())
}

fn name_section(sidebar: &SidebarView, name: &str) {
    wait_until(|| field(sidebar).is_some(), "the name field");
    let field = field(sidebar).expect("the name field");
    field.set_text(name);
    field.emit_activate();
}

#[test]
fn folders_move_between_sections_and_return_to_pinned_when_one_is_removed() {
    gtk_test(
        "ui::window::own_sections::tests::folders_move_between_sections_and_return_to_pinned_when_one_is_removed",
        || {
            with_sidebar(|sidebar| {
                let state = &sidebar.state;
                assert_eq!(
                    shown(sidebar),
                    [section("Pinned", &["Invoices", "Photos", "School"])],
                    "without a section nothing changes"
                );
                state.new_section(Some(pin("Invoices").0));
                name_section(sidebar, "  Work ");
                let work = [
                    section("Work", &["Invoices"]),
                    section("Pinned", &["Photos", "School"]),
                ];
                wait_until(|| shown(sidebar) == work, "Work with its folder");

                state.drop_folders(
                    false,
                    &[pin("Photos"), pin("Contracts")],
                    &PinPlace {
                        section: state.section_of(&pin("Invoices").0),
                        after: Some(pin("Invoices").0),
                        before: None,
                    },
                    |added| assert!(added),
                );
                let filled = [
                    section("Work", &["Invoices", "Contracts", "Photos"]),
                    section("Pinned", &["School"]),
                ];
                wait_until(|| shown(sidebar) == filled, "the dropped folders");

                let id = state.section_of(&pin("Photos").0).expect("in Work");
                let pins = saved_pins();
                state.remove_section(id);
                let everything = [section(
                    "Pinned",
                    &["Invoices", "Contracts", "Photos", "School"],
                )];
                wait_until(|| shown(sidebar) == everything, "everything in Pinned");
                assert_eq!(saved_pins(), pins, "no pin is lost or moved");
            });
        },
    );
}

#[test]
fn a_name_being_typed_survives_a_rebuild_and_can_be_cancelled() {
    gtk_test(
        "ui::window::own_sections::tests::a_name_being_typed_survives_a_rebuild_and_can_be_cancelled",
        || {
            with_sidebar(|sidebar| {
                let state = &sidebar.state;
                state.new_section(None);
                wait_until(|| field(sidebar).is_some(), "the name field");
                field(sidebar).expect("field").set_text("Fam");
                // A drive appearing rebuilds the sidebar at any time.
                state.rebuild();
                assert_eq!(field(sidebar).expect("a new field").text(), "Fam");
                state.cancel_naming();
                wait_until(|| field(sidebar).is_none(), "the field to go");
                state.rebuild();
                assert_eq!(shown(sidebar).len(), 1, "a cancelled section is not made");

                state.new_section(None);
                name_section(sidebar, "Family");
                wait_until(|| shown(sidebar).len() == 2, "the new section");
                let id = state.own_sections.borrow()[0].0;
                state.rename_section(id);
                name_section(sidebar, "   ");
                wait_until(|| field(sidebar).is_none(), "the rename to end");
                state.rebuild();
                assert_eq!(
                    shown(sidebar)[0].0,
                    "Family",
                    "an empty name changes nothing"
                );
            });
        },
    );
}

#[test]
fn an_unpinned_folder_returns_under_pinned_when_pinned_again() {
    gtk_test(
        "ui::window::own_sections::tests::an_unpinned_folder_returns_under_pinned_when_pinned_again",
        || {
            with_sidebar(|sidebar| {
                let state = &sidebar.state;
                let (school, name) = pin("School");
                state.new_section(Some(school.clone()));
                name_section(sidebar, "Family");
                wait_until(
                    || shown(sidebar)[0] == section("Family", &["School"]),
                    "Family",
                );
                state.unpin_location(&school);
                wait_until(|| shown(sidebar)[0] == section("Family", &[]), "no School");
                state.pin_location(school.clone(), name);
                let pinned = section("Pinned", &["Invoices", "Photos", "School"]);
                wait_until(|| shown(sidebar)[1] == pinned, "School under Pinned");
            });
        },
    );
}
