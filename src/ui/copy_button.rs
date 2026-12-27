// SPDX-License-Identifier: MIT

//! Buttons that copy text and show that they did.

use std::{cell::Cell, rc::Rc, time::Duration};

use gtk::{glib, prelude::*};

use super::accessibility;
use crate::{assets::icons, i18n::tr};

/// On the button while it confirms a copy.
pub(super) const COPIED: &str = "copied";
const CONFIRMED_FOR: Duration = Duration::from_secs(2);

/// Puts `text` on the clipboard when it is clicked, then confirms that without changing
/// its size.
pub(super) fn copy_button(
    label: &str,
    class: &str,
    text: impl Fn() -> String + 'static,
) -> gtk::Button {
    let faces = gtk::Stack::new();
    let idle = face(icons::COPY, label);
    let confirming = face(icons::CHECK, "Copied");
    faces.add_child(&idle);
    faces.add_child(&confirming);
    let button = gtk::Button::builder().child(&faces).build();
    button.add_css_class(class);
    let name = tr(label);
    accessibility::set_label(&button, &name);
    let clicks = Rc::new(Cell::new(0_u64));
    button.connect_clicked(move |button| {
        button.clipboard().set_text(&text());
        faces.set_visible_child(&confirming);
        button.add_css_class(COPIED);
        accessibility::set_label(button, &tr("Copied"));
        let click = clicks.get().wrapping_add(1);
        clicks.set(click);
        let (clicks, name) = (clicks.clone(), name.clone());
        let (button, faces, idle) = (button.downgrade(), faces.downgrade(), idle.downgrade());
        glib::timeout_add_local_once(CONFIRMED_FOR, move || {
            if clicks.get() != click {
                return;
            }
            if let (Some(button), Some(faces), Some(idle)) =
                (button.upgrade(), faces.upgrade(), idle.upgrade())
            {
                faces.set_visible_child(&idle);
                button.remove_css_class(COPIED);
                accessibility::set_label(&button, &name);
            }
        });
    });
    button
}

fn face(icon: &str, label: &str) -> gtk::Box {
    let face = gtk::Box::new(gtk::Orientation::Horizontal, 7);
    face.set_halign(gtk::Align::Center);
    face.append(&crate::assets::primary_icon(icon, 15));
    face.append(&gtk::Label::new(Some(&tr(label))));
    face
}
