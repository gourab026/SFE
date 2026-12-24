// SPDX-License-Identifier: MIT

use super::{FileProgressState, FileProgressView};
use crate::ui::modal::close_on_escape;
use crate::ui::progress_dock::CompactProgress;
use gtk::prelude::*;
use std::rc::Rc;

pub(super) fn install_progress_keys(layer: &gtk::Box, action: &Rc<dyn Fn()>) {
    let action = action.clone();
    close_on_escape(layer, move || action());
}

impl FileProgressState {
    /// Hide, the safe choice, takes the primary place and style from Cancel.
    pub(super) fn show_hide_button(&self, hide: &gtk::Button, cancel: &gtk::Button) -> bool {
        let Some(action) = self.hide_action.borrow().clone() else {
            return false;
        };
        hide.set_label(&crate::i18n::tr("Hide"));
        hide.set_visible(true);
        hide.connect_clicked(move |_| action());
        hide.remove_css_class("action-dialog-cancel");
        hide.add_css_class("action-dialog-confirm");
        cancel.remove_css_class("action-dialog-confirm");
        cancel.add_css_class("action-dialog-cancel");
        if let Some(actions) = hide.parent().and_downcast::<gtk::Box>() {
            actions.reorder_child_after(hide, Some(cancel));
        }
        true
    }

    /// Moves a dialog's progress into the dock's card; the operation keeps running.
    pub(in crate::ui::browser) fn move_to_dock(self: &Rc<Self>) {
        self.dock_only.set(true);
        self.hide_action.take();
        let mut view = self.file_progress_view.borrow_mut();
        let Some(view) = view.as_mut() else {
            return;
        };
        if let Some(layer) = view.layer.take() {
            self.dismiss_view_layer(view, &layer);
        }
        if view.compact.is_none() {
            if let Some(parent) = view.speed_graph.parent().and_downcast::<gtk::Box>() {
                parent.remove(&view.speed_graph);
            }
            self.attach_dock(view);
        }
    }

    pub(super) fn attach_dock(self: &Rc<Self>, view: &mut FileProgressView) {
        let compact = Rc::new(CompactProgress::new(&view.overlay, &view.icon_name));
        compact
            .root
            .insert_child_after(&view.speed_graph, compact.progress.parent().as_ref());
        let weak = Rc::downgrade(self);
        compact.set_cancel_action(Rc::new(move || {
            if let Some(state) = weak.upgrade()
                && !state.transfer_cancel_requested.get()
            {
                let action = state
                    .file_progress_view
                    .borrow()
                    .as_ref()
                    .and_then(|view| view.cancel_action.clone());
                if let Some(action) = action {
                    action();
                }
            }
        }));
        self.connect_pause(&compact);
        view.compact = Some(compact);
        self.sync_compact(view);
    }

    pub(super) fn sync_compact(&self, view: &FileProgressView) {
        let Some(compact) = &view.compact else {
            return;
        };
        compact.title.set_text(&view.title.text());
        let transferring = view.transfer_header.is_visible();
        let status = if view.indeterminate.get() {
            "…".to_owned()
        } else if transferring {
            view.transfer_percent.text().to_string()
        } else {
            crate::i18n::percent((view.progress.fraction() * 100.0) as usize)
        };
        compact.status.set_text(&status);
        if self.transfer_cancel_requested.get() && transferring {
            compact.info.set_text(&crate::i18n::tr(
                "Device may still be writing. Do not unplug until the operation stops.",
            ));
        } else if transferring {
            let file = self.current_file_label();
            let description = self.task_description.borrow();
            compact
                .info
                .set_text(file.as_deref().unwrap_or(&description));
        } else {
            compact.info.set_text(&self.task_description.borrow());
        }
        let counted = self
            .transfer_progress
            .get()
            .filter(|_| transferring)
            .map(|snapshot| {
                super::transfer_count(
                    snapshot.completed_items,
                    self.file_operation_progress.get().1,
                    snapshot.completed_files,
                    snapshot.total_files,
                )
            });
        let preparing = matches!(counted, Some(None));
        let count = counted.flatten().map(|(completed, total, _)| {
            format!(
                "{}/{}",
                crate::i18n::integer(completed as u64),
                crate::i18n::integer(total as u64)
            )
        });
        compact.count.set_text(count.as_deref().unwrap_or_default());
        compact.count.set_visible(count.is_some());
        let destination = self.destination_description.borrow();
        let label = self.destination_label.borrow();
        compact
            .destination
            .set_text(if destination.is_empty() { "" } else { &label });
        crate::ui::accessibility::set_description(&compact.destination, Some(&destination));
        compact.destination.set_visible(!destination.is_empty());
        let meta = if preparing {
            crate::i18n::tr("Preparing items…")
        } else if transferring {
            view.transfer_rate.text().into()
        } else {
            view.status.text().into()
        };
        let show_meta = transferring
            || meta != crate::i18n::percent((view.progress.fraction() * 100.0) as usize);
        compact.meta.set_text(if show_meta { &meta } else { "" });
        self.sync_hold(view, compact);
        if !view.indeterminate.get() {
            compact.progress.set_fraction(view.progress.fraction());
        }
        compact
            .cancel
            .set_sensitive(!self.transfer_cancel_requested.get());
        compact
            .cancel
            .set_tooltip_text(Some(&crate::i18n::tr("Cancel operation")));
        crate::ui::accessibility::set_label(&compact.cancel, &view.cancel_label);
    }
}

/// `title` is the untranslated progress title passed by the operation.
pub(super) fn cancel_accessible_label(title: &str) -> String {
    crate::i18n::tr(match title {
        "Copying items" => "Cancel copying",
        "Moving items" => "Cancel moving",
        "Deleting items" => "Cancel deleting",
        "Restoring items" => "Cancel restoring",
        "Compressing items" => "Cancel compressing",
        "Processing archive…" => "Cancel archive processing",
        "Emptying Trash" => "Cancel emptying Trash",
        _ => "Cancel operation",
    })
}
