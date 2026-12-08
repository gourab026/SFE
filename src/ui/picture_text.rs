// SPDX-License-Identifier: MIT

//! Starts the picture text reader after the first window opens and keeps it in
//! step with its settings.

use std::{cell::Cell, path::PathBuf, rc::Rc, sync::OnceLock, time::Duration};

use gtk::glib;

use super::preferences::PreferenceManager;
use crate::services::{
    picture_text::{Models, PictureTextReader, ReaderStatus},
    text_recognition,
};

/// Leaves the first folder to load before any reading starts.
const START_DELAY: Duration = Duration::from_secs(5);

static READER: OnceLock<PictureTextReader> = OnceLock::new();

thread_local! {
    static SCHEDULED: Cell<bool> = const { Cell::new(false) };
}

fn reader() -> &'static PictureTextReader {
    READER.get_or_init(|| {
        PictureTextReader::start(Models {
            directory: text_recognition::directory(),
            installed: text_recognition::is_installed,
        })
    })
}

/// Once per process. With the feature off, the reader only makes sure no text
/// is left from an earlier session.
pub(in crate::ui) fn start_after_first_window(manager: &Rc<PreferenceManager>) {
    if SCHEDULED.replace(true) {
        return;
    }
    let manager = Rc::downgrade(manager);
    glib::timeout_add_local_once(START_DELAY, move || {
        if let Some(manager) = manager.upgrade() {
            apply(&manager);
        }
    });
}

/// Sends the current settings to the reader; turning the feature off deletes
/// the stored text.
pub(in crate::ui) fn apply(manager: &PreferenceManager) {
    let folders = manager
        .picture_text_folders()
        .into_iter()
        .map(PathBuf::from)
        .filter(|folder| folder.is_absolute())
        .collect();
    reader().configure(manager.picture_text_search(), folders);
}

pub(in crate::ui) fn status() -> ReaderStatus {
    READER
        .get()
        .map_or(ReaderStatus::Off, PictureTextReader::status)
}

pub(in crate::ui) fn pause() {
    reader().pause();
}

pub(in crate::ui) fn resume() {
    reader().resume();
}
