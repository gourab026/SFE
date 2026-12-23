// SPDX-License-Identifier: MIT

//! The arrow before a List row's icon that opens its folder in place.

use gtk::{accessible::State, prelude::*};

use crate::{
    app::TreeRow,
    assets::{self, icons},
    i18n::tr,
    ui::accessibility,
};

const INDENT: i32 = 18;
const OPEN: &str = "open";

pub(super) fn button() -> gtk::Button {
    let button = gtk::Button::builder()
        .child(&assets::blank_icon(12))
        .has_frame(false)
        .focusable(false)
        .visible(false)
        .valign(gtk::Align::Center)
        .build();
    button.add_css_class("tree-toggle");
    button
}

/// `None` hides the arrow; a row that is no folder keeps its room, so names line up.
pub(super) fn show(button: &gtk::Button, row: Option<TreeRow>) {
    button.set_visible(row.is_some());
    let Some(row) = row else {
        return;
    };
    button.set_margin_start(row.level as i32 * INDENT);
    let folder = row.open.is_some();
    button.set_opacity(if folder { 1.0 } else { 0.0 });
    button.set_can_target(folder);
    button.update_state(&[State::Hidden(!folder)]);
    if let Some(open) = row.open {
        point(button, open);
    }
}

/// Setting an icon searches all icons of the app, so an arrow that already points
/// the right way is left alone.
fn point(button: &gtk::Button, open: bool) {
    let Some(image) = button.child().and_downcast::<gtk::Image>() else {
        return;
    };
    if image.paintable().is_some() && button.has_css_class(OPEN) == open {
        return;
    }
    let (icon, label) = if open {
        button.add_css_class(OPEN);
        (icons::CHEVRON_DOWN, "Hide the folder's items")
    } else {
        button.remove_css_class(OPEN);
        (icons::CHEVRON_RIGHT, "Show the folder's items here")
    };
    assets::set_primary_icon(&image, icon);
    button.update_state(&[State::Expanded(Some(open))]);
    accessibility::set_tooltip_and_label(button, &tr(label));
}
