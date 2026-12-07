// SPDX-License-Identifier: MIT

use std::{cell::RefCell, time::Duration};

use gtk::prelude::*;

use super::*;
use crate::test_support::gtk_test;

fn wait<T: 'static>(start: impl FnOnce(Box<dyn FnOnce(T)>)) -> T {
    let result = Rc::new(RefCell::new(None));
    let slot = result.clone();
    start(Box::new(move |value| {
        slot.replace(Some(value));
    }));
    let context = glib::MainContext::default();
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while result.borrow().is_none() && std::time::Instant::now() < deadline {
        crate::storage::writer::settle();
        context.iteration(false);
    }
    result.take().expect("the stylesheet work finishes")
}

#[expect(
    deprecated,
    reason = "lookup_color is the only way to read custom named CSS colors"
)]
fn probe(widget: &gtk::Label) -> Option<String> {
    widget
        .style_context()
        .lookup_color("strata_css_probe")
        .map(|color| crate::ui::theme::color_to_hex(&color.to_string()))
}

#[test]
fn replacing_and_removing_the_stylesheet_applies_live_and_keeps_a_backup() {
    gtk_test(
        "ui::theme::custom_css::tests::replacing_and_removing_the_stylesheet_applies_live_and_keeps_a_backup",
        || {
            let manager = ThemeManager::shared();
            let window = gtk::Window::new();
            let label = gtk::Label::new(None);
            window.set_child(Some(&label));
            let path = user_stylesheet_path();

            let created = wait(|done| manager.user_stylesheet(done)).expect("stylesheet");
            assert_eq!(created, path);
            fs::write(&path, "@define-color strata_css_probe #111111;").expect("user edit");
            wait(|done| manager.user_stylesheet(done)).expect("stylesheet");
            assert_eq!(
                fs::read_to_string(&path).expect("kept"),
                "@define-color strata_css_probe #111111;",
                "opening never replaces an existing stylesheet"
            );

            let css = "@define-color strata_css_probe #123456;".to_owned();
            wait(|done| manager.replace_user_stylesheet(css, done)).expect("replace");
            wait(|done: Box<dyn FnOnce(())>| {
                glib::timeout_add_local_once(Duration::from_millis(50), move || done(()));
            });
            assert_eq!(probe(&label).as_deref(), Some("#123456"));
            assert_eq!(
                fs::read_to_string(backup_path(&path)).expect("backup"),
                "@define-color strata_css_probe #111111;"
            );

            wait(|done| manager.remove_user_stylesheet(done)).expect("remove");
            wait(|done: Box<dyn FnOnce(())>| {
                glib::timeout_add_local_once(Duration::from_millis(50), move || done(()));
            });
            assert!(!path.exists());
            assert_eq!(probe(&label), None);
            assert_eq!(
                fs::read_to_string(backup_path(&path)).expect("backup"),
                "@define-color strata_css_probe #123456;"
            );
            wait(|done| manager.remove_user_stylesheet(done)).expect("removing twice is fine");
            window.destroy();
        },
    );
}

#[test]
fn stylesheet_imports_accept_only_small_text_files() {
    gtk_test(
        "ui::theme::custom_css::tests::stylesheet_imports_accept_only_small_text_files",
        || {
            let manager = ThemeManager::shared();
            let source = tempfile::tempdir().expect("fixture directory");
            let read = |name: &str, contents: Option<&[u8]>| {
                let path = source.path().join(name);
                if let Some(contents) = contents {
                    fs::write(&path, contents).expect("fixture");
                }
                wait(|done| manager.read_stylesheet_import(path, done))
            };
            assert_eq!(
                read("ok.css", Some(b".sidebar { opacity: 1; }")).expect("small CSS"),
                ".sidebar { opacity: 1; }"
            );
            let oversized = vec![b' '; CSS_IMPORT_LIMIT as usize + 1];
            for (name, contents) in [
                ("big.css", Some(oversized.as_slice())),
                ("binary.css", Some(&[0xff, 0xfe, 0x00][..])),
                ("", None),
            ] {
                let error = read(name, contents).expect_err(name);
                assert_eq!(error.kind(), io::ErrorKind::InvalidInput, "{name}");
            }
        },
    );
}
