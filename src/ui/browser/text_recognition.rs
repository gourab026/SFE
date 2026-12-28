// SPDX-License-Identifier: MIT

//! Recognize Text: the text in a picture, ready to correct and copy.

use std::rc::Rc;

use gtk::prelude::*;

use super::ViewState;
use crate::{
    model::FileEntry,
    services::text_recognition,
    ui::{
        controls::modal_layout,
        modal::{
            ModalHost, close_on_escape, dismiss_modal_layer, focus_modal_layer, modal_layer,
            remember_modal_focus,
        },
        notice::show_notice,
        projects::NOTICE_TIME,
    },
};

mod view;

use view::RecognitionView;

const PICTURE_EXTENSIONS: [&str; 6] = ["png", "jpg", "jpeg", "webp", "bmp", "gif"];

/// Whether Recognize Text applies to `entry`: a local picture, with the models downloaded.
pub(super) fn offers_recognition(entry: &FileEntry) -> bool {
    is_picture(entry) && text_recognition::is_installed(&text_recognition::directory())
}

/// A local picture of a kind the recognition reads.
pub(super) fn is_picture(entry: &FileEntry) -> bool {
    let has_ending = entry.location.native_path().is_some_and(|path| {
        path.extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                PICTURE_EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str())
            })
    });
    has_ending && !entry.is_directory()
}

impl ViewState {
    pub(super) fn show_text_recognition(self: &Rc<Self>, entry: &FileEntry) {
        let Some(picture) = entry.location.native_path().map(|path| path.to_path_buf()) else {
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
            crate::assets::icons::FILE_TYPE,
            &crate::i18n::tr("Recognize Text"),
            &entry.display_name,
            &crate::i18n::tr("Copy Text"),
        );
        layout.content.add_css_class("recognition-dialog");
        layout
            .subtitle
            .set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        layout.cancel.set_label(&crate::i18n::tr("Close"));
        layout.confirm.set_sensitive(false);
        let view = RecognitionView::new();
        layout.body.append(&view.widget);

        let layer = modal_layer(&layout.content, &overlay, blurred_root.clone(), None);
        remember_modal_focus(&layer, &overlay);
        overlay.add_overlay(&layer);
        let close: Rc<dyn Fn()> = {
            let layer = layer.clone();
            Rc::new(move || dismiss_modal_layer(&layer, &overlay, blurred_root.as_ref()))
        };
        for button in [&layout.close, &layout.cancel] {
            let close = close.clone();
            button.connect_clicked(move |_| close());
        }
        {
            let (view, close, shown) = (view.clone(), close.clone(), self.overlay.downgrade());
            layout.confirm.connect_clicked(move |button| {
                button.clipboard().set_text(&view.text());
                close();
                if let Some(overlay) = shown.upgrade() {
                    show_notice(&overlay, None, &crate::i18n::tr("Text copied"), NOTICE_TIME);
                }
            });
        }
        close_on_escape(&layer, move || close());
        focus_modal_layer(&layer);
        let confirm = layout.confirm.downgrade();
        view.start(text_recognition::directory(), picture, move |found| {
            if let Some(confirm) = confirm.upgrade() {
                confirm.set_sensitive(found);
            }
        });
    }
}
