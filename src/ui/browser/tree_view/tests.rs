// SPDX-License-Identifier: MIT

use std::path::Path;

use super::*;
use crate::{
    adapters::LocalFileSource,
    model::Location,
    test_support::{
        gtk_test,
        widgets::{descendants_of, settle_until},
    },
    ui::browser::PeekBehavior,
};
use gtk::prelude::*;

fn names(view: &BrowserView) -> Vec<String> {
    let browser = view.browser();
    (0..)
        .map_while(|position| browser.entry_at(0, position))
        .map(|entry| entry.display_name)
        .collect()
}

fn shown_in_list(root: &Path) -> (BrowserView, gtk::Window) {
    let view = BrowserView::new(Rc::new(LocalFileSource), PeekBehavior::default());
    let window = gtk::Window::builder()
        .child(&view.overlay())
        .default_width(900)
        .default_height(600)
        .build();
    window.present();
    view.set_view_mode(BrowserMode::List);
    view.navigate_location(Location::local(root));
    settle_until(|| names(&view).len() == 2);
    (view, window)
}

#[test]
fn arrows_open_step_into_and_close_a_folder() {
    gtk_test(
        "ui::browser::tree_view::tests::arrows_open_step_into_and_close_a_folder",
        || {
            crate::ui::prepare_portal_ui();
            let root = tempfile::tempdir().expect("folder");
            std::fs::create_dir(root.path().join("docs")).expect("folder");
            std::fs::write(root.path().join("docs/inner"), "").expect("file");
            std::fs::write(root.path().join("note"), "").expect("file");
            let (view, window) = shown_in_list(root.path());
            let browser = view.browser();
            browser.select(0, 0);

            assert!(view.step_in_tree(true));
            settle_until(|| names(&view) == ["docs", "inner", "note"]);
            std::fs::write(root.path().join("docs/later"), "").expect("file");
            settle_until(|| names(&view) == ["docs", "inner", "later", "note"]);

            assert!(view.step_in_tree(true));
            assert_eq!(browser.focused_item().map(|(_, row, _)| row), Some(1));
            assert!(!view.step_in_tree(true), "a file has nothing to open");
            assert!(view.step_in_tree(false));
            assert_eq!(browser.focused_item().map(|(_, row, _)| row), Some(0));
            assert!(view.step_in_tree(false));
            assert_eq!(names(&view), ["docs", "note"]);
            assert!(!view.step_in_tree(false), "Left is free for the sidebar");
            window.destroy();
        },
    );
}

#[test]
fn the_arrow_button_opens_a_folder_and_other_views_close_it() {
    gtk_test(
        "ui::browser::tree_view::tests::the_arrow_button_opens_a_folder_and_other_views_close_it",
        || {
            crate::ui::prepare_portal_ui();
            let root = tempfile::tempdir().expect("folder");
            std::fs::create_dir(root.path().join("docs")).expect("folder");
            std::fs::write(root.path().join("docs/inner"), "").expect("file");
            std::fs::write(root.path().join("note"), "").expect("file");
            let (view, window) = shown_in_list(root.path());
            let toggles = || {
                descendants_of::<gtk::Button>(view.overlay().upcast_ref::<gtk::Widget>())
                    .into_iter()
                    .filter(|button| button.has_css_class("tree-toggle"))
                    .filter(|button| button.is_mapped() && button.can_target())
                    .collect::<Vec<_>>()
            };
            let opened = || toggles()[0].has_css_class("open");
            settle_until(|| toggles().len() == 1);
            assert!(!opened());
            toggles()[0].emit_clicked();
            settle_until(|| names(&view).len() == 3);
            settle_until(opened);
            toggles()[0].emit_clicked();
            settle_until(|| names(&view).len() == 2);
            settle_until(|| !opened());
            toggles()[0].emit_clicked();
            settle_until(|| names(&view).len() == 3);

            view.browser().reload_active();
            settle_until(|| names(&view) == ["docs", "inner", "note"]);

            view.set_group_by_type(true);
            assert_eq!(names(&view), ["docs", "note"]);
            assert!(toggles().is_empty(), "groups have no tree");
            view.set_group_by_type(false);
            settle_until(|| toggles().len() == 1);
            toggles()[0].emit_clicked();
            settle_until(|| names(&view).len() == 3);

            view.set_view_mode(BrowserMode::Icons);
            assert_eq!(names(&view), ["docs", "note"]);
            view.set_view_mode(BrowserMode::List);
            PreferenceManager::shared().set_expand_folders(false);
            settle_until(|| toggles().is_empty());
            window.destroy();
        },
    );
}

#[test]
fn hiding_hidden_files_closes_an_open_hidden_folder() {
    gtk_test(
        "ui::browser::tree_view::tests::hiding_hidden_files_closes_an_open_hidden_folder",
        || {
            crate::ui::prepare_portal_ui();
            let root = tempfile::tempdir().expect("folder");
            std::fs::create_dir(root.path().join(".cache")).expect("folder");
            std::fs::write(root.path().join(".cache/inner"), "").expect("file");
            std::fs::write(root.path().join("note"), "").expect("file");
            let (view, window) = shown_in_list(root.path());
            let browser = view.browser();
            if !browser.preferences().show_hidden {
                browser.toggle_hidden();
            }
            browser.select(0, 0);
            assert!(view.step_in_tree(true));
            settle_until(|| names(&view) == [".cache", "inner", "note"]);

            browser.toggle_hidden();
            assert_eq!(names(&view), [".cache", "note"]);
            window.destroy();
        },
    );
}

#[test]
fn a_reload_keeps_the_item_selected_inside_a_folder() {
    gtk_test(
        "ui::browser::tree_view::tests::a_reload_keeps_the_item_selected_inside_a_folder",
        || {
            crate::ui::prepare_portal_ui();
            let root = tempfile::tempdir().expect("folder");
            std::fs::create_dir_all(root.path().join("docs/work")).expect("folder");
            std::fs::write(root.path().join("docs/work/inner"), "").expect("file");
            std::fs::write(root.path().join("note"), "").expect("file");
            let (view, window) = shown_in_list(root.path());
            let browser = view.browser();
            browser.select(0, 0);
            assert!(view.step_in_tree(true));
            settle_until(|| names(&view) == ["docs", "work", "note"]);
            browser.select(0, 1);
            assert!(view.step_in_tree(true));
            settle_until(|| names(&view) == ["docs", "work", "inner", "note"]);
            browser.select(0, 2);

            browser.reload_active();
            settle_until(|| names(&view) == ["docs", "work", "inner", "note"]);
            let targets = || {
                view.command_targets()
                    .into_iter()
                    .map(|entry| entry.display_name)
                    .collect::<Vec<_>>()
            };
            settle_until(|| targets() == ["inner"]);
            window.destroy();
        },
    );
}
