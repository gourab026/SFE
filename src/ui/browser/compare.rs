// SPDX-License-Identifier: MIT

//! Compare Files: two selected files side by side as a unified diff.

use std::rc::Rc;

use gtk::prelude::*;

use super::ViewState;
use crate::{
    model::FileEntry,
    ui::{
        controls::modal_layout,
        modal::{
            ModalHost, close_on_escape, dismiss_modal_layer, focus_modal_layer, modal_layer,
            remember_modal_focus,
        },
    },
};

mod view;

use view::{CompareView, Side};

fn side(entry: &FileEntry) -> Option<Side> {
    Some(Side {
        path: entry.location.native_path()?.to_path_buf(),
        name: entry.display_name.clone(),
    })
}

impl ViewState {
    pub(super) fn show_comparison(self: &Rc<Self>, entries: &[FileEntry]) {
        let [left, right] = entries else {
            return;
        };
        let (Some(left), Some(right)) = (side(left), side(right)) else {
            return;
        };
        let Some(ModalHost {
            overlay,
            blurred_root,
        }) = ModalHost::blurred_for(&self.overlay)
        else {
            return;
        };
        let layout = modal_layout(
            crate::assets::icons::SCALE,
            &crate::i18n::tr("Compare Files"),
            &rust_i18n::t!(
                "%{left} and %{right}",
                left = left.name.as_str(),
                right = right.name.as_str()
            ),
            &crate::i18n::tr("Close"),
        );
        layout.content.add_css_class("compare-dialog");
        layout
            .subtitle
            .set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        layout.cancel.set_visible(false);
        let view = CompareView::new();
        layout.body.append(&view.widget);

        let layer = modal_layer(&layout.content, &overlay, blurred_root.clone(), None);
        remember_modal_focus(&layer, &overlay);
        overlay.add_overlay(&layer);
        let close: Rc<dyn Fn()> = {
            let (layer, view) = (layer.clone(), view.clone());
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
        view.start(left, right);
    }
}
