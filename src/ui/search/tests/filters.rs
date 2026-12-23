// SPDX-License-Identifier: MIT

use super::*;
use crate::services::{DateFilter, KindFilter, SizeFilter};

const REQUEST: &str = "report PDFs from last week over 10 MB";

fn asked(dialog: &SearchDialog) -> ReadQuery {
    query::request(&dialog.state)
}

fn button_labelled(widget: &gtk::Widget, text: &str) -> Option<gtk::Button> {
    if let Some(label) = widget.downcast_ref::<gtk::Label>()
        && label.text() == text
    {
        return widget
            .ancestor(gtk::Button::static_type())
            .and_downcast::<gtk::Button>();
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(found) = button_labelled(&current, text) {
            return Some(found);
        }
        child = current.next_sibling();
    }
    None
}

fn press(widget: &gtk::Widget, text: &str) {
    button_labelled(widget, text)
        .unwrap_or_else(|| panic!("a button called {text}"))
        .emit_clicked();
}

#[test]
fn a_typed_request_fills_the_menus_and_a_menu_takes_it_over() {
    crate::test_support::gtk_test(
        "ui::search::tests::filters::a_typed_request_fills_the_menus_and_a_menu_takes_it_over",
        || {
            let (dialog, window) = mapped_dialog(Rc::new(|_| {}));
            let bar = &dialog.state.filter_bar;
            dialog.state.field.set_text(REQUEST);
            assert_eq!(bar.labels(), ["PDF files", "Last 7 days", "Over 10 MB"]);
            assert_eq!(asked(&dialog).text, "report");

            press(bar.root.upcast_ref(), "Any time");
            assert_eq!(dialog.state.field.text(), "report");
            assert_eq!(bar.labels(), ["PDF files", "Any time", "Over 10 MB"]);
            assert_eq!(
                asked(&dialog).filters,
                SearchFilters {
                    kinds: vec![KindFilter::Pdf],
                    changed: None,
                    size: Some(SizeFilter::over(10_000_000)),
                }
            );

            dialog.state.field.set_text("report yesterday");
            assert_eq!(bar.labels(), ["PDF files", "Yesterday", "Over 10 MB"]);
            window.destroy();
        },
    );
}

#[test]
fn results_for_other_filters_are_not_shown() {
    crate::test_support::gtk_test(
        "ui::search::tests::filters::results_for_other_filters_are_not_shown",
        || {
            let (dialog, window) = mapped_dialog(Rc::new(|_| {}));
            dialog.state.field.set_text("report yesterday");
            let deliver = |changed| {
                apply_search_event(
                    &dialog.state,
                    SearchEvent::Results {
                        query: "report".to_owned(),
                        filters: SearchFilters {
                            changed,
                            ..SearchFilters::default()
                        },
                        items: search_items("report", 1),
                        indexing: false,
                        coverage: SearchCoverage::default(),
                        has_more: false,
                        candidates: 1,
                    },
                    None,
                );
                dialog.state.visible_results.borrow().len()
            };
            assert_eq!(deliver(Some(DateFilter::Today)), 0);
            assert_eq!(deliver(Some(DateFilter::Yesterday)), 1);
            window.destroy();
        },
    );
}

#[test]
fn a_saved_search_returns_after_a_restart_until_it_is_removed() {
    crate::test_support::gtk_test(
        "ui::search::tests::filters::a_saved_search_returns_after_a_restart_until_it_is_removed",
        || {
            let (dialog, window) = mapped_dialog(Rc::new(|_| {}));
            let state = &dialog.state;
            state.field.set_text(REQUEST);
            let wanted = asked(&dialog);
            state.filter_bar.save.emit_clicked();
            assert!(!state.filter_bar.save.is_visible(), "already saved");

            saved::forget_for_test();
            state.field.set_text("");
            let name = "report · PDF files · Last 7 days · Over 10 MB";
            press(state.saved.upcast_ref(), name);
            assert_eq!(asked(&dialog), wanted);
            assert!(!state.saved.is_visible());

            state.chosen_filters.take();
            state.field.set_text("");
            let row = button_labelled(state.saved.upcast_ref(), name).expect("saved row");
            row.next_sibling()
                .and_downcast::<gtk::Button>()
                .expect("remove button")
                .emit_clicked();
            saved::forget_for_test();
            assert!(saved::all().is_empty());
            window.destroy();
        },
    );
}

#[test]
fn enter_on_a_filter_menu_does_not_open_the_selected_result() {
    crate::test_support::gtk_test(
        "ui::search::tests::filters::enter_on_a_filter_menu_does_not_open_the_selected_result",
        || {
            let opened = Rc::new(Cell::new(false));
            let activated = opened.clone();
            let (dialog, window) = mapped_dialog(Rc::new(move |_| activated.set(true)));
            dialog.state.field.set_text("report");
            render_results(
                &dialog.state,
                search_items("report", 2),
                false,
                SearchCoverage::default(),
            );
            assert!(dialog.state.filter_bar.save.grab_focus());
            assert!(!emit_key(
                &dialog,
                gtk::gdk::Key::Return,
                gtk::gdk::ModifierType::empty()
            ));
            assert!(!opened.get());
            window.destroy();
        },
    );
}
