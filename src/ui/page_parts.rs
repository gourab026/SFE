// SPDX-License-Identifier: MIT

//! The small widgets the Overview and the project pages are made of.

use gtk::prelude::*;

use super::{accessibility, block_bar, disk_space};
use crate::i18n::tr;

pub(in crate::ui) fn label(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class(class);
    label.set_xalign(0.0);
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    label
}

/// Text that may take several lines.
pub(in crate::ui) fn note(text: &str) -> gtk::Label {
    let label = gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .wrap(true)
        .max_width_chars(60)
        .build();
    label.add_css_class("overview-note");
    label
}

pub(in crate::ui) fn button(text: &str) -> gtk::Button {
    let button = gtk::Button::with_label(&tr(text));
    button.add_css_class("settings-action-button");
    button.set_halign(gtk::Align::Start);
    button
}

pub(in crate::ui) fn primary(text: &str) -> gtk::Button {
    let button = button(text);
    button.add_css_class("primary");
    button
}

pub(in crate::ui) fn link(text: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .label(tr(text))
        .has_frame(false)
        .halign(gtk::Align::Start)
        .valign(gtk::Align::Center)
        .build();
    button.add_css_class("overview-link");
    button
}

/// A bar filled to `share`, from 0 to 1. `name` says what it shows.
pub(in crate::ui) fn bar(share: f64, name: &str, class: &str) -> gtk::Overlay {
    let bar = disk_space::usage_bar();
    bar.add_css_class(class);
    bar.set_value(share.clamp(0.0, 1.0));
    accessibility::set_label(&bar, name);
    let blocks = block_bar::with_blocks(&bar);
    blocks.set_hexpand(true);
    blocks.set_valign(gtk::Align::Center);
    blocks
}

pub(in crate::ui) fn clear(content: &gtk::Box) {
    while let Some(child) = content.first_child() {
        content.remove(&child);
    }
}
