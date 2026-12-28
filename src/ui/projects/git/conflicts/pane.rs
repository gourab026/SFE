// SPDX-License-Identifier: MIT

//! One version of a conflict, with a heading and its buttons.

use std::{path::Path, rc::Weak};

use gtk::prelude::*;

use super::super::{
    Git,
    diff::{Row, Rows},
    parts::{button, filling, label, strip},
};
use crate::i18n::tr;

const LEAST_WIDTH: i32 = 300;
const ROW_HEIGHT: i32 = 22;
/// A longer version scrolls, so the result stays in sight.
const MOST_ROWS: usize = 12;

pub(super) struct Pane {
    pub(super) widget: gtk::Box,
    head: gtk::Box,
    about: gtk::Label,
    lines: Rows,
    scroll: gtk::ScrolledWindow,
}

impl Pane {
    pub(super) fn new(git: &Weak<Git>, name: &str, class: &str) -> Self {
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.set_hexpand(true);
        widget.set_width_request(LEAST_WIDTH);
        let head = strip("head");
        head.add_css_class(class);
        let mark = gtk::Box::builder().valign(gtk::Align::Center).build();
        mark.add_css_class("git-side");
        let about = filling("", "git-quiet");
        head.append(&mark);
        head.append(&label(&tr(name), "git-strong"));
        head.append(&about);
        let lines = Rows::new(git, false);
        let scroll = gtk::ScrolledWindow::builder().child(&lines.list).build();
        widget.append(&head);
        widget.append(&scroll);
        Self {
            widget,
            head,
            about,
            lines,
            scroll,
        }
    }

    pub(super) fn add_button(&self, name: &str) -> gtk::Button {
        let button = button(name);
        self.head.append(&button);
        button
    }

    /// Whose version it is, or where the result comes from.
    pub(super) fn say(&self, text: &str) {
        self.about.set_text(text);
    }

    pub(super) fn show(&self, rows: Vec<Row>, path: &Path) {
        let height = ROW_HEIGHT * rows.len().clamp(1, MOST_ROWS) as i32;
        self.scroll.set_min_content_height(height);
        self.lines.show(rows, path);
        self.scroll.vadjustment().set_value(0.0);
        self.scroll.hadjustment().set_value(0.0);
    }
}
