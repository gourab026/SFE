// SPDX-License-Identifier: MIT

//! Divider positions as shares of the area, which survive another window size.

use std::{cell::Cell, rc::Rc};

use gtk::{glib, prelude::*};

const WHOLE: i32 = 1000;
pub(super) const HALF: u16 = 500;

pub(super) fn pane_divider(orientation: gtk::Orientation) -> gtk::Paned {
    let paned = gtk::Paned::new(orientation);
    paned.add_css_class("split-view");
    paned.set_wide_handle(false);
    paned.set_resize_start_child(true);
    paned.set_resize_end_child(true);
    paned.set_shrink_start_child(false);
    paned.set_shrink_end_child(false);
    paned
}

fn extent(paned: &gtk::Paned) -> i32 {
    if paned.orientation() == gtk::Orientation::Horizontal {
        paned.width()
    } else {
        paned.height()
    }
}

/// The share before the divider, once someone placed it.
pub(super) fn share(paned: &gtk::Paned) -> Option<u16> {
    let extent = extent(paned);
    (paned.is_position_set() && extent > 0).then(|| {
        let share = i64::from(paned.position()) * i64::from(WHOLE) / i64::from(extent);
        share.clamp(0, i64::from(WHOLE)) as u16
    })
}

/// Places the divider as soon as the area has a size.
pub(super) fn place(paned: &gtk::Paned, share: u16) {
    paned.add_tick_callback(move |paned, _| {
        let extent = extent(paned);
        if extent <= 0 {
            return glib::ControlFlow::Continue;
        }
        paned.set_position(extent * i32::from(share).min(WHOLE) / WHOLE);
        glib::ControlFlow::Break
    });
}

pub(super) fn halve(paned: &gtk::Paned) {
    place(paned, HALF);
}

/// Keeps the dividers of two rows in line, whichever of them is dragged.
pub(super) fn align([first, second]: [&gtk::Paned; 2]) {
    let following = Rc::new(Cell::new(false));
    for (led, other) in [(first, second), (second, first)] {
        let other = other.downgrade();
        let following = following.clone();
        led.connect_position_notify(move |led| {
            if following.get() {
                return;
            }
            let (led, other, following) = (led.downgrade(), other.clone(), following.clone());
            // The position also changes while GTK lays out, when a sibling must not move.
            glib::idle_add_local_full(glib::Priority::HIGH_IDLE, move || {
                if let (Some(led), Some(other)) = (led.upgrade(), other.upgrade())
                    && led.position() != other.position()
                {
                    following.set(true);
                    other.set_position(led.position());
                    following.set(false);
                }
                glib::ControlFlow::Break
            });
        });
    }
}
