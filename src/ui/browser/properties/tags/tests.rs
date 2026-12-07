// SPDX-License-Identifier: MIT

use std::time::{Duration, Instant};

use super::*;
use crate::test_support::gtk_test;

fn settle_until(done: impl Fn() -> bool) {
    let context = glib::MainContext::default();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !done() && Instant::now() < deadline {
        context.iteration(false);
    }
}

fn descendants<T: IsA<gtk::Widget>>(root: &gtk::Widget) -> Vec<T> {
    let mut found = Vec::new();
    let mut child = root.first_child();
    while let Some(widget) = child {
        found.extend(descendants::<T>(&widget));
        if let Ok(widget) = widget.clone().downcast::<T>() {
            found.push(widget);
        }
        child = widget.next_sibling();
    }
    found
}

fn entry(widget: &gtk::Box) -> gtk::Entry {
    descendants::<gtk::Entry>(widget.upcast_ref())
        .into_iter()
        .next()
        .expect("tag field")
}

fn message(widget: &gtk::Box) -> Option<String> {
    descendants::<gtk::Label>(widget.upcast_ref())
        .into_iter()
        .find(|label| label.has_css_class("properties-tags-message") && label.is_visible())
        .map(|label| label.text().to_string())
}

#[test]
fn typing_and_removing_tags_changes_the_file_and_explains_refusals() {
    gtk_test(
        "ui::browser::properties::tags::tests::typing_and_removing_tags_changes_the_file_and_explains_refusals",
        || {
            let directory = tempfile::tempdir().expect("tag directory");
            let path = directory.path().join("notes.txt");
            std::fs::write(&path, "x").expect("file");
            if matches!(file_tags::write(&path, &[]), Err(TagError::Unsupported)) {
                let widget = section(path);
                settle_until(|| message(&widget).is_some());
                assert_eq!(
                    message(&widget).as_deref(),
                    Some("This drive can't store tags.")
                );
                assert!(!entry(&widget).is_sensitive());
                return;
            }
            file_tags::write(&path, &["kept".into()]).expect("seed tag");

            let widget = section(path.clone());
            let field = entry(&widget);
            settle_until(|| field.is_sensitive());
            assert!(
                field.is_sensitive(),
                "tags did not load: {:?}",
                message(&widget)
            );
            field.set_text("  urgent ");
            field.emit_activate();
            settle_until(|| file_tags::read(&path).is_ok_and(|tags| tags.len() == 2));
            assert_eq!(file_tags::read(&path).expect("tags"), ["kept", "urgent"]);
            settle_until(|| field.is_sensitive() && field.text().is_empty());

            field.set_text("a,b");
            field.emit_activate();
            assert_eq!(
                message(&widget).as_deref(),
                Some("A tag can't contain a comma or a line break.")
            );
            assert_eq!(file_tags::read(&path).expect("tags"), ["kept", "urgent"]);

            let remove = descendants::<gtk::Button>(widget.upcast_ref())
                .into_iter()
                .find(|button| button.has_css_class("keymap-chip-remove"))
                .expect("remove button of the first tag");
            remove.emit_clicked();
            settle_until(|| file_tags::read(&path).is_ok_and(|tags| tags.len() == 1));
            assert_eq!(file_tags::read(&path).expect("tags"), ["urgent"]);
        },
    );
}
