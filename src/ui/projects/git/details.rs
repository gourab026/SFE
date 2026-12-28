// SPDX-License-Identifier: MIT

//! Git's own words, for whoever wants to read or copy them.

use gtk::prelude::*;

use crate::{
    assets::icons,
    i18n::tr,
    ui::{
        accessibility,
        controls::modal_layout,
        projects::dialogs::{present, text_area},
    },
};

const HEIGHT: i32 = 160;

pub(super) fn show(anchor: &impl IsA<gtk::Widget>, words: &str) {
    let layout = modal_layout(icons::GIT_BRANCH, &tr("What Git said"), "", &tr("Copy"));
    let (scroll, text) = text_area(HEIGHT);
    text.set_editable(false);
    text.set_monospace(true);
    text.buffer().set_text(words);
    accessibility::set_label(&text, &tr("What Git said"));
    layout.body.append(&scroll);
    layout.cancel.set_label(&tr("Close"));
    if let Some(close) = present(anchor, &layout) {
        let words = words.to_owned();
        layout.confirm.connect_clicked(move |button| {
            button.clipboard().set_text(&words);
            close();
        });
    }
}
