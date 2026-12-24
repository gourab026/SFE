// SPDX-License-Identifier: MIT

//! The few kinds of widgets the Overview is made of.

use gtk::prelude::*;

use crate::{
    i18n::tr,
    ui::{accessibility, block_bar, disk_space},
};

pub(super) fn label(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class(class);
    label.set_xalign(0.0);
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    label
}

/// Text that may take several lines.
pub(super) fn note(text: &str) -> gtk::Label {
    let label = gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .wrap(true)
        .max_width_chars(60)
        .build();
    label.add_css_class("overview-note");
    label
}

pub(super) fn button(text: &str) -> gtk::Button {
    let button = gtk::Button::with_label(&tr(text));
    button.add_css_class("settings-action-button");
    button.set_halign(gtk::Align::Start);
    button
}

pub(super) fn primary(text: &str) -> gtk::Button {
    let button = button(text);
    button.add_css_class("primary");
    button
}

pub(super) fn link(text: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .label(tr(text))
        .has_frame(false)
        .halign(gtk::Align::Start)
        .valign(gtk::Align::Center)
        .build();
    button.add_css_class("overview-link");
    button
}

/// A heading with room for links at its end.
pub(super) fn heading(text: &str) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    let title = label(&tr(text), "overview-title");
    title.set_hexpand(true);
    row.append(&title);
    row
}

/// A bar filled to `share`, from 0 to 1. `name` says what it shows.
pub(super) fn bar(share: f64, name: &str, class: &str) -> gtk::Overlay {
    let bar = disk_space::usage_bar();
    bar.add_css_class(class);
    bar.set_value(share.clamp(0.0, 1.0));
    accessibility::set_label(&bar, name);
    let blocks = block_bar::with_blocks(&bar);
    blocks.set_hexpand(true);
    blocks.set_valign(gtk::Align::Center);
    blocks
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

pub(super) fn clear(content: &gtk::Box) {
    while let Some(child) = content.first_child() {
        content.remove(&child);
    }
}
