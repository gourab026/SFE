// SPDX-License-Identifier: MIT

//! Find Duplicates: a folder's identical files, with chosen copies sent to the Trash.

use std::{path::PathBuf, rc::Rc};

use gtk::prelude::*;

use super::ViewState;
use crate::{
    model::Location,
    ui::{
        controls::{ModalTone, modal_layout_with_tone},
        modal::{
            ModalHost, close_on_escape, dismiss_modal_layer, focus_modal_layer, modal_layer,
            remember_modal_focus, show_error_dialog,
        },
    },
};

mod view;

use view::DuplicatesView;

impl ViewState {
    pub(super) fn show_duplicates(self: &Rc<Self>, root: PathBuf) {
        if crate::adapters::mount_watch::latest().is_remote_share(&root) {
            show_error_dialog(
                &self.overlay,
                &crate::i18n::tr("Find Duplicates"),
                &crate::i18n::tr("Duplicates can only be found on this computer's drives."),
            );
            return;
        }
        let Some(ModalHost {
            overlay,
            blurred_root,
        }) = ModalHost::blurred_for(&self.overlay)
        else {
            return;
        };
        let layout = modal_layout_with_tone(
            crate::assets::icons::COPY,
            &crate::i18n::tr("Find Duplicates"),
            &super::paths::compact_display_path(&Location::local(root.clone())),
            &crate::i18n::tr("Move to Trash"),
            ModalTone::Accent,
        );
        layout.content.add_css_class("duplicates-dialog");
        layout.confirm.add_css_class("danger");
        layout
            .subtitle
            .set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        let view = DuplicatesView::new(root, layout.confirm.clone());
        layout.body.append(&view.widget);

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
        for button in [&layout.close, &layout.cancel] {
            let close = close.clone();
            button.connect_clicked(move |_| close());
        }
        let escaped = close.clone();
        close_on_escape(&layer, move || escaped());
        let weak = Rc::downgrade(self);
        let confirmed = view.clone();
        layout.confirm.connect_clicked(move |_| {
            let (weak, close) = (weak.clone(), close.clone());
            confirmed.confirm(move |paths| {
                let Some(state) = weak.upgrade() else {
                    return;
                };
                if paths.is_empty() {
                    return;
                }
                close();
                state.trash_dropped_locations(paths.into_iter().map(Location::local).collect());
            });
        });
        focus_modal_layer(&layer);
        view.start();
    }
}
