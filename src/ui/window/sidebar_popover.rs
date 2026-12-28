// SPDX-License-Identifier: MIT

//! The right-click popover shared by sidebar place and device rows.

use std::{cell::RefCell, rc::Rc};

use gtk::{glib, prelude::*};

/// A popover anchored to `row` that shows `menu`.
pub(super) fn context_popover(row: &impl IsA<gtk::Widget>, menu: &gtk::Box) -> gtk::Popover {
    let popover = gtk::Popover::builder()
        .child(menu)
        .autohide(true)
        .has_arrow(false)
        .build();
    popover.add_css_class("folder-context-popover");
    popover.set_parent(row);
    popover
}

pub(super) fn popdown(popover: &glib::WeakRef<gtk::Popover>) {
    if let Some(popover) = popover.upgrade() {
        popover.popdown();
    }
}

/// Opens `popover` at the pointer on a secondary click on `row`. Closing it gives focus
/// back to the widget that had it, not to the row.
pub(super) fn open_on_secondary_click(row: &gtk::Button, popover: &gtk::Popover) {
    let context = gtk::GestureClick::new();
    context.set_button(3);
    let weak_popover = popover.downgrade();
    let focused_before = return_focus_on_close(row, popover);
    context.connect_pressed(move |gesture, _, x, y| {
        gesture.set_state(gtk::EventSequenceState::Claimed);
        let Some(popover) = weak_popover.upgrade() else {
            return;
        };
        let focus = gesture
            .widget()
            .and_then(|row| row.root())
            .and_then(|root| root.focus());
        focused_before.replace(focus.map(|focus| focus.downgrade()));
        popover.set_pointing_to(Some(&gtk::gdk::Rectangle::new(
            x.round() as i32,
            y.round() as i32,
            1,
            1,
        )));
        popover.popup();
    });
    row.add_controller(context);
}

type FocusedBefore = Rc<RefCell<Option<glib::WeakRef<gtk::Widget>>>>;

fn return_focus_on_close(row: &gtk::Button, popover: &gtk::Popover) -> FocusedBefore {
    let focused_before = FocusedBefore::default();
    let (weak_row, before) = (row.downgrade(), focused_before.clone());
    popover.connect_closed(move |_| {
        let before = before.take().and_then(|before| before.upgrade());
        if let Some(row) = weak_row.upgrade() {
            return_focus(&row, before.as_ref());
        }
        // GTK can hand focus to the row after this signal.
        let weak_row = weak_row.clone();
        glib::idle_add_local_once(move || {
            if let Some(row) = weak_row.upgrade() {
                return_focus(&row, before.as_ref());
            }
        });
    });
    focused_before
}

/// Leaves focus alone once a menu action has moved it elsewhere.
fn return_focus(row: &gtk::Button, before: Option<&gtk::Widget>) {
    let Some(root) = row.root() else {
        return;
    };
    let on_row = root
        .focus()
        .is_none_or(|focus| &focus == row || focus.is_ancestor(row));
    if on_row {
        root.set_focus(before.filter(|widget| widget.is_mapped()));
    }
}
