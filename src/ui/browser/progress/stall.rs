// SPDX-License-Identifier: MIT

//! Says when a transfer waits for its drive, where the last speed would otherwise stay on show.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

use gtk::glib;

use super::FileProgressState;

const STALLED_AFTER: Duration = Duration::from_secs(5);

#[derive(Default)]
pub(super) struct StallWatch {
    last_update: Cell<Option<Instant>>,
    source: RefCell<Option<glib::SourceId>>,
}

impl StallWatch {
    pub(super) fn clear(&self) {
        self.last_update.set(None);
        if let Some(source) = self.source.take() {
            source.remove();
        }
    }
}

impl FileProgressState {
    pub(super) fn watch_for_stall(self: &Rc<Self>) {
        self.stall.last_update.set(Some(Instant::now()));
        if self.stall.source.borrow().is_none() {
            self.check_for_stall_in(STALLED_AFTER);
        }
    }

    fn check_for_stall_in(self: &Rc<Self>, wait: Duration) {
        let weak = Rc::downgrade(self);
        let source = glib::timeout_add_local_once(wait, move || {
            let Some(state) = weak.upgrade() else {
                return;
            };
            state.stall.source.take();
            let Some(last) = state.stall.last_update.get() else {
                return;
            };
            match STALLED_AFTER.checked_sub(last.elapsed()) {
                Some(left) if !left.is_zero() => state.check_for_stall_in(left),
                _ => state.show_stall(),
            }
        });
        self.stall.source.replace(Some(source));
    }

    fn show_stall(&self) {
        let explained = self.flushing_to_device.get()
            || self.transfer_cancel_requested.get()
            || self.hold.is_held();
        if explained {
            return;
        }
        if let Some(view) = self.file_progress_view.borrow().as_ref() {
            view.transfer_rate
                .set_text(&crate::i18n::tr("Waiting for device…"));
            self.sync_compact(view);
        }
    }
}
