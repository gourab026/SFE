// SPDX-License-Identifier: MIT

//! The framed panels the project pages are made of.

use gtk::prelude::*;

use crate::{
    i18n::tr,
    ui::{page_parts::label, settings::WrapRow},
};

const GAP: i32 = 16;
/// The narrowest a panel gets before those beside it move below.
pub(super) const PANEL_WIDTH: i32 = 300;

/// A frame with a heading, room for a link or a note beside it, and a body.
pub(super) struct Panel {
    pub(super) frame: gtk::Box,
    pub(super) head: gtk::Box,
    pub(super) body: gtk::Box,
}

impl Panel {
    pub(super) fn new(title: &str) -> Self {
        let frame = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let (head, body) = fill_frame(&frame, title);
        Self { frame, head, body }
    }
}

/// Makes a panel of `frame` and gives back its heading's row and its body.
pub(super) fn fill_frame(frame: &gtk::Box, title: &str) -> (gtk::Box, gtk::Box) {
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    let title = label(&tr(title), "overview-title");
    title.set_hexpand(true);
    head.append(&title);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 4);
    body.set_margin_top(10);
    frame.add_css_class("project-panel");
    frame.set_width_request(PANEL_WIDTH);
    frame.set_hexpand(true);
    frame.append(&head);
    frame.append(&body);
    (head, body)
}

/// Panels side by side and equally tall, below each other where there is no room.
pub(super) fn panel_row(parent: &gtk::Box) -> WrapRow {
    let row = WrapRow::new(GAP).with_equal_heights();
    parent.append(&row);
    row
}

pub(super) fn column() -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Vertical, GAP)
}
