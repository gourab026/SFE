// SPDX-License-Identifier: MIT

use std::fs;

use super::*;
use crate::{
    adapters::LocalFileSource,
    test_support::{
        gtk_test, present_window,
        widgets::{descendants_of, settle_until},
    },
    ui::browser::{BrowserMode, PeekBehavior},
};

fn dialog(view: &BrowserView) -> Option<gtk::Widget> {
    descendants_of::<gtk::Box>(view.overlay().upcast_ref())
        .into_iter()
        .find(|content| content.has_css_class("select-pattern-dialog"))
        .map(Cast::upcast)
}

fn type_pattern(view: &BrowserView, text: &str) -> gtk::Button {
    assert!(view.show_select_by_pattern());
    let dialog = dialog(view).expect("the dialog");
    descendants_of::<gtk::Entry>(&dialog)[0].set_text(text);
    descendants_of::<gtk::Button>(&dialog)
        .into_iter()
        .find(|button| button.label().as_deref() == Some("Select"))
        .expect("the confirm button")
}

fn selected(view: &BrowserView) -> Vec<String> {
    let mut names: Vec<_> = view
        .browser()
        .selected_entries()
        .into_iter()
        .map(|entry| entry.display_name)
        .collect();
    names.sort();
    names
}

#[test]
fn matching_names_are_selected_in_every_view_and_hidden_ones_are_left_out() {
    gtk_test(
        "ui::browser::select_by_pattern::tests::matching_names_are_selected_in_every_view_and_hidden_ones_are_left_out",
        || {
            crate::ui::prepare_portal_ui();
            let folder = tempfile::tempdir().expect("folder");
            for name in ["a.pdf", "B.PDF", "c.txt", "d.jpg", ".hidden.pdf"] {
                fs::write(folder.path().join(name), name).expect("file");
            }
            let view = BrowserView::new(Rc::new(LocalFileSource), PeekBehavior::default());
            let window = gtk::Window::builder()
                .child(&view.overlay())
                .default_width(900)
                .default_height(600)
                .build();
            present_window(&window);
            view.browser().navigate(Location::local(folder.path()));
            for mode in [BrowserMode::Columns, BrowserMode::Icons, BrowserMode::List] {
                view.set_view_mode(mode);
                settle_until(|| {
                    view.displayed_order(0)
                        .is_some_and(|order| order.len() == 4)
                });
                assert!(!type_pattern(&view, "*.zip").is_sensitive(), "{mode:?}");
                settle_until(|| true);
                let folder = Folder {
                    depth: 0,
                    location: Location::local(folder.path()),
                };
                let pattern = NamePattern::parse("*.pdf, d.*").expect("pattern");
                view.select_matching(&folder, &pattern);
                assert_eq!(selected(&view), ["B.PDF", "a.pdf", "d.jpg"], "{mode:?}");
                let gone = Folder {
                    location: Location::local("/elsewhere"),
                    ..folder
                };
                assert!(view.matching_positions(&gone, &pattern).is_empty());
                descendants_of::<gtk::Button>(&dialog(&view).expect("the dialog"))
                    .into_iter()
                    .find(|button| button.label().as_deref() == Some("Cancel"))
                    .expect("Cancel")
                    .emit_clicked();
                settle_until(|| dialog(&view).is_none());
            }
            type_pattern(&view, "*.txt").emit_clicked();
            settle_until(|| dialog(&view).is_none());
            assert_eq!(selected(&view), ["c.txt"]);
            window.destroy();
        },
    );
}
