// SPDX-License-Identifier: MIT

use super::super::ready_made::{append, request};
use super::*;
use crate::model::action::examples::ready_made_actions;

fn buttons(widget: &gtk::Widget, found: &mut Vec<gtk::Button>) {
    if let Some(button) = widget.downcast_ref::<gtk::Button>() {
        found.push(button.clone());
    }
    let mut child = widget.first_child();
    while let Some(widget) = child {
        buttons(&widget, found);
        child = widget.next_sibling();
    }
}

#[test]
fn every_ready_made_action_is_a_valid_action_of_its_own() {
    let mut ids = std::collections::HashSet::new();
    for example in ready_made_actions() {
        let request = request(example);
        let definition = request.definition;
        definition
            .validate()
            .unwrap_or_else(|error| panic!("{}: {error:?}", example.id));
        let script = request.script.expect("script");
        assert_eq!(definition.run.entrypoint, Some(script.file_name));
        assert!(definition.interpreter_for_source(&script.contents).is_ok());
        assert!(ids.insert(example.id), "{} is used twice", example.id);
        assert!(crate::ui::actions::is_known_action_icon(example.icon));
        assert_eq!(definition.run.confirm, example.changes_originals);
    }
}

#[test]
fn a_ready_made_action_is_added_once_and_offered_again_after_it_is_deleted() {
    crate::test_support::gtk_test(
        "ui::settings::actions::tests::ready_made::a_ready_made_action_is_added_once_and_offered_again_after_it_is_deleted",
        || {
            let directory = tempfile::tempdir().expect("fixture");
            let registry = ActionRegistry::new(crate::adapters::LocalActionStore::at(
                directory.path().join("actions"),
            ));
            let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
            append(&page, &registry);
            let mut found = Vec::new();
            buttons(page.upcast_ref(), &mut found);
            assert_eq!(found.len(), ready_made_actions().len());
            let place = ready_made_actions()
                .iter()
                .position(|example| example.id == "join-pdfs")
                .expect("join-pdfs");
            let add = &found[place];
            assert!(add.is_visible());

            add.emit_clicked();
            wait_for("the action", || {
                registry.catalog().get("join-pdfs").is_some()
            });
            let catalog = registry.catalog();
            let action = catalog.get("join-pdfs").expect("listed");
            assert!(action.definition.enabled);
            assert_eq!(action.definition.when.extensions, ["pdf"]);
            assert_eq!(action.definition.when.min_items, 2);
            assert!(directory.path().join("actions/join-pdfs/main.py").exists());
            wait_for("the button to give way", || !add.is_visible());

            let deleted = registry.delete("join-pdfs".to_owned());
            glib::MainContext::default()
                .block_on(deleted)
                .expect("deleted");
            wait_for("the offer", || add.is_visible());
        },
    );
}
