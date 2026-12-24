// SPDX-License-Identifier: MIT

//! Free up space: caches, thumbnails, old downloads and rebuildable project folders
//! in the home folder, with the chosen ones sent to the Trash.

use std::rc::Rc;

use gtk::prelude::*;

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

use view::FreeUpSpaceView;

impl ViewState {
    pub(super) fn show_free_up_space(self: &Rc<Self>) {
        let Some(ModalHost {
            overlay,
            blurred_root,
        }) = ModalHost::blurred_for(&self.overlay)
        else {
            return;
        };
        let layout = modal_layout_with_tone(
            crate::assets::icons::HARD_DRIVE,
            &crate::i18n::tr("Free up space"),
            &crate::i18n::tr(
                "Caches, thumbnails, old downloads and rebuildable project folders in your home folder",
            ),
            &crate::i18n::tr("Move to Trash"),
            ModalTone::Accent,
        );
        layout.content.add_css_class("duplicates-dialog");
        layout.content.add_css_class("free-up-space-dialog");
        layout.confirm.add_css_class("danger");
        let view = FreeUpSpaceView::new(layout.confirm.clone());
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
        let emptied = close.clone();
        view.empty_trash.connect_clicked(move |_| {
            emptied();
            if let Some(state) = weak.upgrade() {
                state.load_trash_summary();
            }
        });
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
        view.start(crate::services::cleanup::Roots::current());
    }
}
