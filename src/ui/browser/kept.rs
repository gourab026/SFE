// SPDX-License-Identifier: MIT

//! Files whose seven days are over, on their way to the Trash.

use std::rc::Rc;

use super::{BrowserView, ViewState};
use crate::{
    app::{UndoAction, undo_steps},
    i18n::tr,
    model::{FileEntry, Location},
    ui::{keep_until, notice, projects::NOTICE_TIME},
};

impl BrowserView {
    /// Puts the files in the Trash, then says so and offers Undo.
    pub(crate) fn trash_kept(&self, entries: Vec<FileEntry>) {
        if entries.is_empty() {
            return;
        }
        let leaving = entries.iter().map(|entry| entry.location.clone()).collect();
        self.state.kept_leaving.replace(leaving);
        self.state.browser.delete(entries, false);
        if !self.state.browser.has_foreground_operation() {
            self.state.kept_leaving.take();
        }
    }
}

impl ViewState {
    pub(super) fn keep_for_some_days(&self, entry: &FileEntry) {
        let text = if keep_until::mark(entry) {
            rust_i18n::t!(
                "“%{name}” goes to the Trash in 7 days, unless you change it.",
                name = entry.display_name
            )
            .into_owned()
        } else {
            tr("This file can't be marked.")
        };
        notice::show_status(&self.overlay, &text, NOTICE_TIME);
    }

    pub(super) fn keep_for_good(&self, entry: &FileEntry) {
        keep_until::unmark(entry);
        let text = rust_i18n::t!("“%{name}” stays.", name = entry.display_name);
        notice::show_status(&self.overlay, &text, NOTICE_TIME);
    }

    pub(super) fn kept_files_left(self: &Rc<Self>, left: Vec<Location>) {
        if left.is_empty() {
            return;
        }
        let weak = Rc::downgrade(self);
        let text = crate::i18n::count("kept_files_left", left.len());
        notice::show_offer(&self.overlay, &text, &tr("Undo"), move || {
            if let Some(state) = weak.upgrade() {
                let view = BrowserView { state };
                if is_last_step(&left) {
                    view.undo_last_operation();
                } else {
                    view.show_undo_history();
                }
            }
        });
    }
}

/// Something else may have been done since.
fn is_last_step(trashed: &[Location]) -> bool {
    undo_steps(false).first().is_some_and(|step| {
        step.action == UndoAction::Trashed
            && step.items == trashed.len()
            && trashed.contains(&step.first)
    })
}
