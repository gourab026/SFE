// SPDX-License-Identifier: MIT

use super::super::macro_editor::{MacroForm, draft};
use super::*;

fn registry(directory: &tempfile::TempDir) -> Rc<ActionRegistry> {
    ActionRegistry::new(crate::adapters::LocalActionStore::at(
        directory.path().join("actions"),
    ))
}

#[test]
fn a_macro_adds_the_ready_made_actions_it_uses_and_keeps_its_rules_when_edited() {
    crate::test_support::gtk_test(
        "ui::settings::actions::tests::macro_form::a_macro_adds_the_ready_made_actions_it_uses_and_keeps_its_rules_when_edited",
        || {
            let directory = tempfile::tempdir().expect("fixture");
            let registry = registry(&directory);
            let form = MacroForm::new(registry.clone(), EditorMode::Create, draft());
            form.name.set_text("Join PDFs");
            form.add_step("join-pdfs");
            assert!(form.read().is_err(), "one step is not a macro");
            form.add_step("pdf-text");
            let definition = form.read().expect("two steps");
            assert_ne!(definition.id, "join-pdfs", "an id a step uses stays free");
            assert_eq!(definition.when.extensions, ["pdf"]);
            assert_eq!(definition.when.min_items, 2);

            let id = definition.id.clone();
            glib::MainContext::default()
                .block_on(form.store(definition))
                .expect("saved");
            let catalog = registry.catalog();
            let saved = catalog.get(&id).expect("listed");
            let steps: Vec<_> = saved.steps().iter().map(|step| step.id()).collect();
            assert_eq!(steps, ["join-pdfs", "pdf-text"]);

            let mut edited = saved.definition.clone();
            edited.when.max_items = Some(9);
            let form = MacroForm::new(registry.clone(), EditorMode::Edit, edited);
            form.name.set_text("Join and read");
            let edited = form.read().expect("still valid");
            assert_eq!(edited.id, id);
            assert_eq!(edited.when.max_items, Some(9));
        },
    );
}
