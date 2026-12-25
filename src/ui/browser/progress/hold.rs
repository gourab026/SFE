// SPDX-License-Identifier: MIT

//! Pausing a copy from its card, and what the card shows while the copy waits.

use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    time::Instant,
};

use gtk::prelude::*;

use super::{FileProgressState, FileProgressView};
use crate::{
    app::copy_turns::{CopyControl, CopyState},
    assets::{self, icons},
    ui::{accessibility, progress_dock::CompactProgress},
};

/// The copy a card shows. The operation owns it, so it is gone once the copy has ended.
#[derive(Default)]
pub(super) struct CopyHold {
    copy: RefCell<Weak<CopyControl>>,
    held_since: Cell<Option<Instant>>,
    shown: Cell<Option<CopyState>>,
}

impl CopyHold {
    fn state(&self) -> Option<CopyState> {
        self.copy.borrow().upgrade().map(|copy| copy.state())
    }

    pub(super) fn is_held(&self) -> bool {
        self.held_since.get().is_some()
    }

    pub(super) fn clear(&self) {
        self.copy.take();
        self.held_since.set(None);
        self.shown.set(None);
    }
}

impl FileProgressState {
    pub(super) fn follow_copy(self: &Rc<Self>, copy: Option<Rc<CopyControl>>) {
        self.hold.clear();
        let Some(copy) = copy else {
            return;
        };
        let weak = Rc::downgrade(self);
        copy.connect_changed(move || {
            if let Some(state) = weak.upgrade() {
                state.copy_hold_changed();
            }
        });
        self.hold.copy.replace(Rc::downgrade(&copy));
        self.copy_hold_changed();
    }

    fn copy_hold_changed(self: &Rc<Self>) {
        let held = self
            .hold
            .state()
            .is_some_and(|state| state != CopyState::Running);
        if held == self.hold.is_held() {
            self.sync_card();
            return;
        }
        if held {
            self.hold.held_since.set(Some(Instant::now()));
            self.awake.take();
            self.sync_card();
            return;
        }
        self.keep_awake();
        if let Some(since) = self.hold.held_since.take() {
            self.transfer_rate.borrow_mut().skip(since.elapsed());
        }
        if self.transfer_progress.get().is_some() {
            self.render_current_progress();
        }
        self.sync_card();
        if let Some(view) = self.file_progress_view.borrow().as_ref()
            && view.indeterminate.get()
        {
            view.ensure_indeterminate_pulse();
        }
    }

    fn sync_card(&self) {
        if let Some(view) = self.file_progress_view.borrow().as_ref() {
            self.sync_compact(view);
        }
    }

    pub(super) fn connect_pause(self: &Rc<Self>, card: &CompactProgress) {
        let weak = Rc::downgrade(self);
        card.pause.connect_clicked(move |_| {
            let Some(copy) = weak
                .upgrade()
                .and_then(|state| state.hold.copy.borrow().upgrade())
            else {
                return;
            };
            match copy.state() {
                CopyState::Running => copy.pause(),
                CopyState::Paused | CopyState::Waiting => copy.resume(),
            }
        });
    }

    pub(super) fn sync_hold(&self, view: &FileProgressView, card: &CompactProgress) {
        let ending = self.transfer_cancel_requested.get() || self.flushing_to_device.get();
        let state = self.hold.state().filter(|_| !ending);
        card.pause.set_visible(state.is_some());
        if let Some(state) = state
            && self.hold.shown.replace(Some(state)) != Some(state)
        {
            show_pause_action(&card.pause, state);
        }
        let status = match state {
            Some(CopyState::Paused) => "Paused",
            Some(CopyState::Waiting) => "Waiting for another copy…",
            Some(CopyState::Running) | None => return,
        };
        view.indeterminate.set(false);
        card.meta.set_text(&crate::i18n::tr(status));
    }
}

fn show_pause_action(button: &gtk::Button, state: CopyState) {
    let (icon, label) = match state {
        CopyState::Running => (icons::PAUSE, "Pause copying"),
        CopyState::Paused => (icons::PLAY, "Resume copying"),
        CopyState::Waiting => (icons::PLAY, "Start now"),
    };
    if let Some(image) = button.child().and_downcast::<gtk::Image>() {
        assets::set_primary_icon(&image, icon);
    }
    let label = crate::i18n::tr(label);
    button.set_tooltip_text(Some(&label));
    accessibility::set_label(button, &label);
}
