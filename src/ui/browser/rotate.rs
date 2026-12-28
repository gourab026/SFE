// SPDX-License-Identifier: MIT

//! Rotate Left and Rotate Right, and taking them back.

use std::{path::PathBuf, rc::Rc};

use gtk::{gio, glib};

use super::{BrowserView, ViewState};
use crate::{
    app::{RememberedPress, RotationReplay},
    i18n::tr,
    model::{FileEntry, Location},
    services::{
        image_rotation::{Turn, is_rotatable},
        rotate_picture,
    },
    ui::modal::show_error_dialog,
};

/// Whether Rotate applies to every one of `entries`.
pub(super) fn can_rotate(entries: &[FileEntry]) -> bool {
    !entries.is_empty()
        && entries.iter().all(|entry| {
            !entry.is_directory() && entry.location.native_path().is_some_and(is_rotatable)
        })
}

/// Turns `pictures` one after another and says which are done and what went wrong first.
async fn turn_all(pictures: Vec<Location>, turn: Turn) -> (Vec<Location>, Option<String>) {
    let mut turned = Vec::new();
    let mut problem = None;
    for picture in pictures {
        let Some(path) = picture.native_path().map(PathBuf::from) else {
            continue;
        };
        let result = gio::spawn_blocking(move || rotate_picture(&path, turn))
            .await
            .unwrap_or_else(|_| Err(crate::services::UNEXPECTED_SYSTEM_ERROR.to_owned()));
        match result {
            Ok(()) => turned.push(picture),
            Err(error) => {
                problem
                    .get_or_insert_with(|| format!("{}: {}", picture.display_name(), tr(&error)));
            }
        }
    }
    (turned, problem)
}

impl ViewState {
    pub(super) fn rotate_entries(self: &Rc<Self>, entries: Vec<FileEntry>, turn: Turn) {
        if !can_rotate(&entries) {
            return;
        }
        let pictures: Vec<Location> = entries.into_iter().map(|entry| entry.location).collect();
        let Some(generation) = self.browser.begin_rotation(pictures.clone(), turn) else {
            return;
        };
        let browser = self.browser.clone();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let (turned, problem) = turn_all(pictures, turn).await;
            let pressed = browser.finish_rotation(generation, &turned);
            if let Some(state) = weak.upgrade() {
                state.after_rotation(pressed, problem);
            }
        });
    }

    pub(super) fn replay_rotation(self: &Rc<Self>, replay: RotationReplay) {
        let browser = self.browser.clone();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let (turned, problem) = turn_all(replay.pictures.clone(), replay.turn).await;
            let pressed = browser.finish_rotation_replay(&replay, turned);
            if let Some(state) = weak.upgrade() {
                state.after_rotation(pressed, problem);
            }
        });
    }

    fn after_rotation(self: &Rc<Self>, pressed: Option<RememberedPress>, problem: Option<String>) {
        if let Some(problem) = problem {
            self.show_rotation_problem(&problem);
        }
        let view = BrowserView {
            state: self.clone(),
        };
        match pressed {
            Some(RememberedPress::Undo) => view.undo_last_operation(),
            Some(RememberedPress::Redo) => view.redo_last_operation(),
            None => false,
        };
    }

    fn show_rotation_problem(&self, problem: &str) {
        show_error_dialog(&self.overlay, &tr("Unable to rotate the picture"), problem);
    }
}
