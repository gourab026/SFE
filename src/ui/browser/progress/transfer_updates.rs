// SPDX-License-Identifier: MIT

use super::{
    FileProgressState, FileProgressView, PROGRESS_THROTTLE_INTERVAL, STALLED_CANCEL_DELAY,
    TransferProgressSnapshot, transfer_progress_status, transfer_rate_status,
};
use crate::ui::browser::entry::format_file_size;
use gtk::glib;
use gtk::prelude::*;
use std::rc::Rc;
use std::time::Instant;

impl TransferProgressSnapshot {
    fn is_terminal(&self, total_items: usize) -> bool {
        (total_items > 0 && self.completed_items >= total_items)
            || self
                .total_files
                .is_some_and(|total| total > 0 && self.completed_files >= total)
            || self
                .total_bytes
                .is_some_and(|total| total > 0 && self.transferred_bytes >= total)
    }

    fn is_initial(&self) -> bool {
        self.completed_items == 0 && self.completed_files == 0 && self.transferred_bytes == 0
    }
}

impl FileProgressState {
    pub(in crate::ui::browser) fn update_transfer_progress(
        self: &Rc<Self>,
        completed_items: usize,
        completed_files: usize,
        total_files: Option<usize>,
        transferred_bytes: u64,
        total_bytes: Option<u64>,
    ) {
        let snapshot = TransferProgressSnapshot {
            completed_items,
            completed_files,
            total_files,
            transferred_bytes,
            total_bytes,
        };
        if self.transfer_progress.replace(Some(snapshot)) != Some(snapshot) {
            // A move flushes on its way too, and copies on after that.
            self.flushing_to_device.set(false);
        }
        self.watch_for_stall();
        let measured = transferred_bytes > 0
            && !self.hold.is_held()
            && self
                .transfer_rate
                .borrow_mut()
                .sample(Instant::now(), &snapshot);
        let progress_view = self.file_progress_view.borrow();
        let Some(view) = progress_view.as_ref() else {
            return;
        };
        if measured {
            view.speed_graph.queue_draw();
        }
        let total_items = self.file_operation_progress.get().1;
        let is_initial = snapshot.is_initial();
        let now = Instant::now();
        if !snapshot.is_terminal(total_items) && !is_initial && rendered_recently(view, now) {
            self.schedule_throttled_render();
            return;
        }
        if !is_initial {
            view.last_transfer_render.set(Some(now));
        }
        if let Some(source) = self.transfer_render_source.take() {
            source.remove();
        }
        self.render_transfer_progress(view, &snapshot, total_items);
        drop(progress_view);
        if self.flushing_to_device.get() {
            self.apply_device_flush_status();
        }
        self.sync_after_transfer_update();
    }

    /// The name of the file being copied, with its size once known.
    pub(super) fn current_file_label(&self) -> Option<String> {
        let file = self.transfer_current_file.borrow();
        let name = file.as_deref().filter(|name| !name.is_empty())?;
        Some(match self.transfer_current_file_bytes.get() {
            Some(bytes) => format!("{name} ({})", format_file_size(bytes)),
            None => name.to_owned(),
        })
    }

    fn schedule_throttled_render(self: &Rc<Self>) {
        if self.transfer_render_source.borrow().is_some() {
            return;
        }
        let weak = Rc::downgrade(self);
        let source = glib::timeout_add_local_once(PROGRESS_THROTTLE_INTERVAL, move || {
            let Some(state) = weak.upgrade() else {
                return;
            };
            state.transfer_render_source.take();
            if let Some(snapshot) = state.transfer_progress.get() {
                state.update_transfer_progress(
                    snapshot.completed_items,
                    snapshot.completed_files,
                    snapshot.total_files,
                    snapshot.transferred_bytes,
                    snapshot.total_bytes,
                );
            }
        });
        self.transfer_render_source.replace(Some(source));
    }

    fn render_transfer_progress(
        &self,
        view: &FileProgressView,
        snapshot: &TransferProgressSnapshot,
        total_items: usize,
    ) {
        let current_file = self.current_file_label();
        let (status, bytes, items, fraction) = transfer_progress_status(
            snapshot.completed_items,
            total_items,
            snapshot.completed_files,
            snapshot.total_files,
            snapshot.transferred_bytes,
            snapshot.total_bytes,
            current_file.as_deref(),
        );
        view.status_row.set_visible(false);
        view.transfer_header.set_visible(true);
        view.transfer_footer.set_visible(true);
        view.transfer_percent.set_text(&status);
        view.transfer_bytes.set_text(&bytes);
        view.transfer_items.set_text(&items);
        view.speed_graph.set_visible(true);
        let rate = self.transfer_rate.borrow();
        view.transfer_rate.set_text(&transfer_rate_status(
            rate.bytes_per_second(),
            rate.seconds_left(snapshot),
        ));
        if let Some(layer) = view.layer.borrow().as_ref() {
            layer.add_css_class("transfer-progress-dialog");
        }
        view.indeterminate.set(fraction.is_none());
        if let Some(fraction) = fraction {
            view.progress.set_fraction(fraction);
        }
    }

    fn sync_after_transfer_update(&self) {
        if self.transfer_cancel_requested.get() {
            self.apply_transfer_cancel_status();
        }
        if let Some(view) = self.file_progress_view.borrow().as_ref() {
            self.sync_compact(view);
        }
    }

    pub(super) fn request_transfer_cancel(self: &Rc<Self>, on_cancel: &Rc<dyn Fn()>) {
        if self.transfer_cancel_requested.replace(true) {
            return;
        }
        self.apply_transfer_cancel_status();
        let weak = Rc::downgrade(self);
        let timeout = glib::timeout_add_local_once(STALLED_CANCEL_DELAY, move || {
            let Some(state) = weak.upgrade() else {
                return;
            };
            state.transfer_cancel_timeout.borrow_mut().take();
            if state.transfer_cancel_requested.get() {
                state.transfer_cancel_timed_out.set(true);
                state.apply_transfer_cancel_status();
            }
        });
        self.transfer_cancel_timeout.replace(Some(timeout));
        on_cancel();
    }

    pub(super) fn apply_transfer_cancel_status(&self) {
        let progress_view = self.file_progress_view.borrow();
        let Some(view) = progress_view.as_ref() else {
            return;
        };
        if self.transfer_cancel_timed_out.get() {
            view.title
                .set_text(&crate::i18n::tr("Device not responding"));
            view.subtitle.set_text(&crate::i18n::tr(
                "Cancellation is still pending. The device may still be writing; do not unplug it.",
            ));
            view.subtitle.set_wrap(true);
            view.subtitle.set_max_width_chars(60);
        } else {
            view.title
                .set_text(&crate::i18n::tr("Cancelling transfer…"));
            view.subtitle.set_text(&crate::i18n::tr(
                "Waiting for the active write to stop. The device may still be writing.",
            ));
            view.subtitle.set_wrap(true);
        }
        view.cancel
            .set_label(&crate::i18n::tr("Cancellation requested"));
        view.cancel.set_sensitive(false);
        view.transfer_rate
            .set_text(&crate::i18n::tr("Waiting for device…"));
        view.indeterminate.set(true);
        view.ensure_indeterminate_pulse();
        self.sync_compact(view);
    }

    pub(in crate::ui::browser) fn show_device_flush_status(&self) {
        self.flushing_to_device.set(true);
        self.apply_device_flush_status();
    }

    pub(super) fn apply_device_flush_status(&self) {
        let progress_view = self.file_progress_view.borrow();
        let Some(view) = progress_view.as_ref() else {
            return;
        };
        if self.transfer_progress.get().is_some() {
            view.transfer_percent.set_text("…");
            view.transfer_rate
                .set_text(&crate::i18n::tr("Writing to device…"));
        } else {
            view.status.set_text(&crate::i18n::tr("Writing to device…"));
        }
        view.indeterminate.set(true);
        crate::ui::block_bar::pulse(&view.progress);
        view.ensure_indeterminate_pulse();
        drop(progress_view);
        self.sync_after_transfer_update();
    }
}

fn rendered_recently(view: &FileProgressView, now: Instant) -> bool {
    view.last_transfer_render
        .get()
        .is_some_and(|last| now.duration_since(last) < PROGRESS_THROTTLE_INTERVAL)
}
