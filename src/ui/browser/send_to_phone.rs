// SPDX-License-Identifier: MIT

//! Send to phone: shares the chosen files and folders (as zips) at a QR code link on the local
//! network until the dialog closes, the user stops it, or ten minutes pass.

use std::{path::Path, rc::Rc};

use super::ViewState;
use crate::{
    model::Location,
    ui::{
        controls::{ModalTone, modal_layout_with_tone},
        modal::{
            ModalHost, close_on_escape, dismiss_modal_layer, focus_modal_layer, modal_layer,
            remember_modal_focus,
        },
    },
};

mod view;

use view::SendToPhoneView;

impl ViewState {
    pub(super) fn show_send_to_phone(self: &Rc<Self>, sources: Vec<Location>) {
        use gtk::prelude::*;
        let Some(ModalHost {
            overlay,
            blurred_root,
        }) = ModalHost::blurred_for(&self.overlay)
        else {
            return;
        };
        let layout = modal_layout_with_tone(
            crate::assets::icons::NETWORK,
            &crate::i18n::tr("Send to phone"),
            &crate::i18n::tr(
                "Scan the code with your phone's camera. Your phone must be on the same Wi-Fi.",
            ),
            &crate::i18n::tr("Stop sharing"),
            ModalTone::Accent,
        );
        layout.content.add_css_class("send-to-phone-dialog");
        layout.cancel.set_visible(false);
        let view = SendToPhoneView::new();
        layout.body.append(&view.widget);
        view.stop_when_removed();

        let layer = modal_layer(&layout.content, &overlay, blurred_root.clone(), None);
        remember_modal_focus(&layer, &overlay);
        overlay.add_overlay(&layer);
        let close: Rc<dyn Fn()> = {
            let (layer, overlay, view) = (layer.clone(), overlay.clone(), view.clone());
            Rc::new(move || {
                view.stop();
                dismiss_modal_layer(&layer, &overlay, blurred_root.as_ref());
            })
        };
        for button in [&layout.close, &layout.confirm] {
            let close = close.clone();
            button.connect_clicked(move |_| close());
        }
        close_on_escape(&layer, move || close());
        focus_modal_layer(&layer);
        let paths = sources
            .iter()
            .filter_map(Location::native_path)
            .map(Path::to_path_buf)
            .collect();
        view.start(paths);
    }
}
