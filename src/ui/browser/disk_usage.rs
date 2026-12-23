// SPDX-License-Identifier: MIT

//! Disk Usage: what fills a folder or a drive, one folder at a time.

use std::{path::PathBuf, rc::Rc};

use gtk::prelude::*;

use super::{BrowserView, ViewState};
use crate::{
    i18n::tr,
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

use view::UsageView;

impl BrowserView {
    pub(crate) fn show_disk_usage(&self, root: PathBuf) {
        self.state.show_disk_usage(root);
    }
}

impl ViewState {
    pub(super) fn show_disk_usage(self: &Rc<Self>, root: PathBuf) {
        if crate::adapters::mount_watch::latest().is_remote_share(&root) {
            show_error_dialog(
                &self.overlay,
                &tr("Disk Usage"),
                &tr("Only this computer's drives can be measured."),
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
            crate::assets::icons::HARD_DRIVE,
            &tr("Disk Usage"),
            &super::paths::compact_display_path(&Location::local(root.clone())),
            &tr("Open Folder"),
            ModalTone::Accent,
        );
        layout.content.add_css_class("duplicates-dialog");
        layout
            .subtitle
            .set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        layout.cancel.set_label(&tr("Close"));

        let layer = modal_layer(&layout.content, &overlay, blurred_root.clone(), None);
        remember_modal_focus(&layer, &overlay);
        overlay.add_overlay(&layer);
        let dismiss: Rc<dyn Fn()> = {
            let (layer, overlay) = (layer.clone(), overlay.clone());
            Rc::new(move || dismiss_modal_layer(&layer, &overlay, blurred_root.as_ref()))
        };
        let (weak, left) = (Rc::downgrade(self), dismiss.clone());
        let view = UsageView::new(root, layout.subtitle.clone(), move |location, is_file| {
            left();
            let Some(state) = weak.upgrade() else {
                return;
            };
            match location.parent().filter(|_| is_file) {
                Some(parent) => state.reveal_locations(parent, vec![location], false),
                None => state.browser.navigate_location(location, false),
            }
        });
        layout.body.append(&view.widget);
        for button in [&layout.close, &layout.cancel] {
            let dismiss = dismiss.clone();
            button.connect_clicked(move |_| dismiss());
        }
        close_on_escape(&layer, move || dismiss());
        focus_modal_layer(&layer);
        view.start();
        layout.confirm.connect_clicked(move |_| view.open_folder());
    }
}
