// SPDX-License-Identifier: MIT

use super::*;

fn history_button(open: &OpenWindow, index: u32) -> gtk::Button {
    class_in_shown_pane(open.content.toolbar().upcast_ref(), "history-buttons")
        .first()
        .and_then(|buttons| buttons.observe_children().item(index))
        .and_downcast::<gtk::Button>()
        .expect("history button")
}

#[test]
fn back_and_forward_follow_the_history() {
    gtk_test(
        "ui::window::tests::preferences::toolbar::back_and_forward_follow_the_history",
        || {
            let open = OpenWindow::open();
            let directory = load_folder(&open);
            let (back, forward) = (history_button(&open, 0), history_button(&open, 1));
            let browser = open.content.browser.browser();
            let parent = crate::model::Location::local(directory.path());
            let child = crate::model::Location::local(directory.path().join("child"));
            open.content.browser.navigate_location(child.clone());
            wait_until(|| browser.active_location() == Some(child.clone()) && back.is_sensitive());
            assert!(!forward.is_sensitive());

            back.emit_clicked();
            wait_until(|| browser.active_location() == Some(parent.clone()));
            wait_until(|| forward.is_sensitive());
            forward.emit_clicked();
            wait_until(|| browser.active_location() == Some(child.clone()));
        },
    );
}

#[test]
fn close_this_pane_closes_the_active_column_and_leaves_the_first_one() {
    gtk_test(
        "ui::window::tests::preferences::toolbar::close_this_pane_closes_the_active_column_and_leaves_the_first_one",
        || {
            let open = OpenWindow::open();
            let _directory = load_folder(&open);
            assert!(!more_row(&open, "Close this pane").get_visible());
            open_child_column(&open);
            let browser = open.content.browser.browser();
            browser.focus_active();
            wait_until(|| open.content.browser.closable_toolbar_pane() == Some(1));

            let close = more_row(&open, "Close this pane");
            assert!(close.get_visible());
            // Closing the menu may have moved focus to the first column.
            browser.focus_active();
            wait_until(|| open.content.browser.closable_toolbar_pane() == Some(1));
            close.emit_clicked();
            // A late focus change must not make another pane the target.
            browser.set_active_column(0);
            wait_until(|| browser.column_snapshot(1).is_none());
            assert!(browser.column_snapshot(0).is_some());
            assert!(!more_row(&open, "Close this pane").get_visible());
        },
    );
}

#[test]
fn the_filter_row_opens_the_active_pane_filter_in_every_view() {
    gtk_test(
        "ui::window::tests::preferences::toolbar::the_filter_row_opens_the_active_pane_filter_in_every_view",
        || {
            let open = OpenWindow::open();
            let _directory = load_folder(&open);
            for mode in [BrowserMode::Columns, BrowserMode::Icons, BrowserMode::List] {
                open.content.browser.set_view_mode(mode);
                wait_until(|| !column_loading(&open, 0));
                open.content.browser.browser().focus_active();
                more_row(&open, "Filter this folder").emit_clicked();
                wait_until(|| open.content.browser.filter_has_focus());
            }
        },
    );
}
