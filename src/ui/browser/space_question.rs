// SPDX-License-Identifier: MIT

//! Asks what to do with a copy or move its destination has too little room for.

use std::{cell::Cell, rc::Rc};

use gtk::prelude::*;

use super::ViewState;
use crate::{
    i18n::{file_size, tr},
    services::SpaceShort,
    ui::{
        controls::{
            ModalTone, focus_button, message_dialog_description, message_dialog_layout,
            stack_actions_when_constrained,
        },
        modal::{
            ModalHost, close_on_escape, dismiss_modal_layer, modal_layer, remember_modal_focus,
        },
    },
};

#[cfg(test)]
mod tests;

fn room_text(short: &SpaceShort) -> String {
    rust_i18n::t!(
        "This needs %{needed}, but the destination has only %{free} free.",
        needed = file_size(short.needed),
        free = file_size(short.free)
    )
    .into_owned()
}

impl ViewState {
    pub(super) fn ask_for_space(&self, short: &SpaceShort) {
        let Some(ModalHost {
            overlay,
            blurred_root,
        }) = ModalHost::blurred_for(&self.overlay)
        else {
            return;
        };
        let title = tr("Not enough space");
        let text = room_text(short);
        self.file_progress().notify_question(&title, &text);
        let layout = message_dialog_layout(
            crate::assets::icons::TRIANGLE_ALERT,
            &title,
            &text,
            &tr(if short.moving {
                "Move anyway"
            } else {
                "Copy anyway"
            }),
            ModalTone::Accent,
        );
        layout.body.append(&message_dialog_description(&tr(
            "If you go on, SFE writes what fits, stops when the destination is full, and tells you what is missing.",
        )));
        stack_actions_when_constrained(&layout);

        let layer = modal_layer(
            &layout.content,
            &overlay,
            blurred_root.clone(),
            Some(Rc::new(|| true)),
        );
        remember_modal_focus(&layer, &overlay);
        overlay.add_overlay(&layer);
        let answered = Cell::new(false);
        let (decision, dismissed) = (short.decision.clone(), layer.clone());
        let answer = Rc::new(move |go_on| {
            if !answered.replace(true) {
                dismiss_modal_layer(&dismissed, &overlay, blurred_root.as_ref());
                decision.answer(go_on);
            }
        });
        for button in [&layout.cancel, &layout.close] {
            let answer = answer.clone();
            button.connect_clicked(move |_| answer(false));
        }
        let going_on = answer.clone();
        layout.confirm.connect_clicked(move |_| going_on(true));
        close_on_escape(&layer, move || answer(false));
        focus_button(&layout.cancel);
    }
}
