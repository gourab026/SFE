// SPDX-License-Identifier: MIT

//! The few kinds of widgets the Overview is made of.

use gtk::prelude::*;

use crate::i18n::tr;

pub(super) use crate::ui::page_parts::{bar, button, clear, label, link, note, primary};

/// A heading with room for links at its end.
pub(super) fn heading(text: &str) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    let title = label(&tr(text), "overview-title");
    title.set_hexpand(true);
    row.append(&title);
    row
}

pub(super) struct ItemRow {
    pub(super) button: gtk::Button,
    pub(super) detail: gtk::Label,
    pub(super) trailing: gtk::Label,
}

/// Something to open: an icon, its name over a quieter line, and a word at the end.
pub(super) fn item_row(icon: &impl IsA<gtk::Widget>, name: &str, detail: &str) -> ItemRow {
    let name = label(name, "project-row-name");
    name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    let detail = label(detail, "project-row-detail");
    detail.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    let names = gtk::Box::new(gtk::Orientation::Vertical, 0);
    names.set_hexpand(true);
    names.set_valign(gtk::Align::Center);
    names.append(&name);
    names.append(&detail);
    let trailing = gtk::Label::new(None);
    trailing.add_css_class("project-row-detail");
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    content.append(icon);
    content.append(&names);
    content.append(&trailing);
    let button = gtk::Button::builder()
        .child(&content)
        .has_frame(false)
        .build();
    button.add_css_class("project-row-main");
    button.add_css_class("overview-row");
    ItemRow {
        button,
        detail,
        trailing,
    }
}
