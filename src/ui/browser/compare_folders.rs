// SPDX-License-Identifier: MIT

//! Compare Folders: what differs between two folders, and copying only that.

use std::{collections::VecDeque, path::PathBuf, rc::Rc};

use gtk::{glib, prelude::*};

use super::{BrowserView, ViewState};
use crate::{
    app::BrowserEvent,
    i18n::tr,
    model::Location,
    services::{OperationRequestId, PasteItem},
    ui::{
        controls::{ModalTone, modal_layout_with_tone},
        modal::{
            ModalHost, close_on_escape, dismiss_modal_layer, focus_modal_layer, modal_layer,
            remember_modal_focus, show_error_dialog,
        },
    },
};

mod view;

use view::FoldersView;

/// Items for one destination folder.
pub(super) type CopyBatch = (Location, Vec<PasteItem>);

/// Copies into several folders, one after another.
#[derive(Default)]
pub(super) struct CopyQueue {
    waiting: VecDeque<CopyBatch>,
    running: Option<OperationRequestId>,
}

impl BrowserView {
    pub(crate) fn show_folder_comparison(&self, folders: [PathBuf; 2]) {
        self.state.show_folder_comparison(folders);
    }
}

impl ViewState {
    pub(super) fn show_folder_comparison(self: &Rc<Self>, folders: [PathBuf; 2]) {
        let mounts = crate::adapters::mount_watch::latest();
        if folders.iter().any(|folder| mounts.is_remote_share(folder)) {
            show_error_dialog(
                &self.overlay,
                &tr("Compare Folders"),
                &tr("Only folders on this computer's drives can be compared."),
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
            crate::assets::icons::SCALE,
            &tr("Compare Folders"),
            &tr("Copy only what differs. Nothing is deleted."),
            &tr("Copy Selected"),
            ModalTone::Accent,
        );
        layout.content.add_css_class("duplicates-dialog");
        layout.cancel.set_label(&tr("Close"));
        let view = FoldersView::new(folders, layout.confirm.clone());
        layout.body.append(&view.widget);

        let layer = modal_layer(&layout.content, &overlay, blurred_root.clone(), None);
        remember_modal_focus(&layer, &overlay);
        overlay.add_overlay(&layer);
        let dismiss: Rc<dyn Fn()> = {
            let layer = layer.clone();
            Rc::new(move || dismiss_modal_layer(&layer, &overlay, blurred_root.as_ref()))
        };
        for button in [&layout.close, &layout.cancel] {
            let dismiss = dismiss.clone();
            button.connect_clicked(move |_| dismiss());
        }
        let escaped = dismiss.clone();
        close_on_escape(&layer, move || escaped());
        focus_modal_layer(&layer);
        view.start();
        let weak = Rc::downgrade(self);
        layout.confirm.connect_clicked(move |_| {
            let (weak, dismiss) = (weak.clone(), dismiss.clone());
            view.confirm(move |batches| {
                dismiss();
                if let Some(state) = weak.upgrade() {
                    state.copy_batches(batches);
                }
            });
        });
    }

    fn copy_batches(self: &Rc<Self>, batches: Vec<CopyBatch>) {
        let idle = {
            let mut queue = self.copy_queue.borrow_mut();
            queue.waiting.extend(batches);
            queue.running.is_none()
        };
        if idle {
            self.copy_next_batch();
        }
    }

    fn copy_next_batch(self: &Rc<Self>) {
        let next = self.copy_queue.borrow_mut().waiting.pop_front();
        let Some((destination, items)) = next else {
            return;
        };
        let before = self.browser.last_started_operation();
        self.browser.transfer(destination, items, false, false);
        let started = self.browser.last_started_operation();
        let mut queue = self.copy_queue.borrow_mut();
        if started == before {
            // The browser refused it and said why.
            queue.waiting.clear();
        } else {
            queue.running = started;
        }
    }

    /// Goes on with the next folder, or drops the rest after a cancelled or failed copy.
    pub(super) fn copy_batch_ended(self: &Rc<Self>, id: OperationRequestId, event: &BrowserEvent) {
        {
            let mut queue = self.copy_queue.borrow_mut();
            if queue.running != Some(id) {
                return;
            }
            queue.running = None;
            if !matches!(event, BrowserEvent::TransferCompleted { .. }) {
                queue.waiting.clear();
            }
        }
        let weak = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            if let Some(state) = weak.upgrade()
                && state.copy_queue.borrow().running.is_none()
            {
                state.copy_next_batch();
            }
        });
    }
}

#[cfg(test)]
mod tests;
