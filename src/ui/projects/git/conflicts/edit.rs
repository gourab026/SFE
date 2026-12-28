// SPDX-License-Identifier: MIT

//! Writes the result of one conflict by hand.

use gtk::prelude::*;

use super::{
    Conflicts,
    panes::{chosen, conflict},
};
use crate::{
    assets::icons,
    i18n::tr,
    services::git::{Choice, Piece},
    ui::{
        accessibility,
        controls::modal_layout,
        projects::{
            dialogs::{buffer_text, present, text_area},
            git::Git,
        },
    },
};

const HEIGHT: i32 = 160;

pub(super) fn ask(view: &Conflicts, git: &Git) {
    let Some(before) = view.start() else {
        return;
    };
    let layout = modal_layout(
        icons::GIT_COMMIT,
        &tr("Edit result"),
        &tr("It takes the place of this conflict only."),
        &tr("Apply"),
    );
    let (scroll, text) = text_area(HEIGHT);
    text.add_css_class("monospace");
    text.set_wrap_mode(gtk::WrapMode::None);
    scroll.set_hscrollbar_policy(gtk::PolicyType::Automatic);
    accessibility::set_label(&text, &tr("Result"));
    text.buffer().set_text(&before);
    layout.body.append(&scroll);
    let Some(close) = present(&git.widget, &layout) else {
        return;
    };
    text.grab_focus();
    let (view, git) = (view.weak.clone(), git.weak.clone());
    layout.confirm.connect_clicked(move |_| {
        close();
        if let (Some(view), Some(git)) = (view.upgrade(), git.upgrade()) {
            let own = ended(buffer_text(&text.buffer()));
            view.choose(&git, Choice::Own(own.into_bytes()));
        }
    });
}

/// The line after the conflict has to start on its own.
fn ended(mut text: String) -> String {
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text
}

impl Conflicts {
    /// What the field starts with: the choice so far, or both versions. `None` for text
    /// a field cannot hold without changing it.
    fn start(&self) -> Option<String> {
        let open = self.open.borrow();
        let open = open.as_ref()?;
        let piece: &Piece = conflict(&open.conflicted, open.index)?;
        let made = chosen(piece, open.choices.get(open.index));
        let text = made.or_else(|| chosen(piece, Some(&Choice::Both)))?;
        String::from_utf8(text.into_owned()).ok()
    }
}
