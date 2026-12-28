// SPDX-License-Identifier: MIT

//! The line that says what runs, what is done, or why something was not done.

use gtk::prelude::*;

use super::{
    messages::{Message, Tone},
    parts::{action, clear, label},
};
use crate::{
    assets::{self, icons},
    i18n::tr,
    ui::{accessibility, controls::pane_header_action},
};

const ICON_SIZE: i32 = 16;
const TONES: [&str; 4] = ["working", "done", "warning", "error"];

pub(super) type Run = Box<dyn Fn()>;

pub(super) struct Notice {
    pub(super) widget: gtk::Box,
    icon: gtk::Image,
    title: gtk::Label,
    text: gtk::Label,
    actions: gtk::Box,
}

impl Notice {
    pub(super) fn new() -> Self {
        let widget = gtk::Box::builder()
            .orientation(gtk::Orientation::Horizontal)
            .spacing(10)
            .visible(false)
            .accessible_role(gtk::AccessibleRole::Status)
            .build();
        widget.add_css_class("git-notice");
        let icon = gtk::Image::builder().pixel_size(ICON_SIZE).build();
        icon.add_css_class("git-mark");
        let title = label("", "git-strong");
        let text = label("", "git-quiet");
        for label in [&title, &text] {
            label.set_wrap(true);
            label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        }
        text.set_hexpand(true);
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 18);
        widget.append(&icon);
        widget.append(&title);
        widget.append(&text);
        widget.append(&actions);
        Self {
            widget,
            icon,
            title,
            text,
            actions,
        }
    }

    pub(super) fn show(&self, message: &Message, offer: Option<(&str, Run)>) {
        let (icon, tone) = match message.tone {
            Tone::Working => (icons::SCAN_RUNNING, TONES[0]),
            Tone::Done => (icons::SCAN_CLEAN, TONES[1]),
            Tone::Warning => (icons::SCAN_ATTENTION, TONES[2]),
            Tone::Error => (icons::SCAN_PROBLEM, TONES[3]),
        };
        self.icon.set_icon_name(Some(icon));
        for class in TONES {
            self.widget.remove_css_class(class);
        }
        self.widget.add_css_class(tone);
        self.title.set_text(&message.title);
        self.say(&message.text);
        clear(&self.actions);
        if let Some((name, run)) = offer {
            let button = action(name);
            button.connect_clicked(move |_| run());
            self.actions.append(&button);
        }
        if message.tone != Tone::Working {
            self.actions.append(&self.close_button());
        }
        self.widget.set_visible(true);
    }

    /// Changes the second part only, such as how far something is.
    pub(super) fn say(&self, text: &str) {
        if self.text.text() != text {
            self.text.set_text(text);
        }
    }

    pub(super) fn hide(&self) {
        self.widget.set_visible(false);
    }

    fn close_button(&self) -> gtk::Button {
        let button = gtk::Button::builder()
            .child(&assets::primary_icon(icons::X, 14))
            .has_frame(false)
            .build();
        pane_header_action(&button);
        accessibility::set_tooltip_and_label(&button, &tr("Close"));
        let widget = self.widget.downgrade();
        button.connect_clicked(move |_| {
            if let Some(widget) = widget.upgrade() {
                widget.set_visible(false);
            }
        });
        button
    }
}
