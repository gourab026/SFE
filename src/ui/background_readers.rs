// SPDX-License-Identifier: MIT

//! Starts the background readers, text in pictures and search by meaning,
//! after the first window opens and keeps them in step with their settings.

use std::{
    cell::Cell,
    path::PathBuf,
    rc::Rc,
    sync::{Arc, OnceLock},
    time::Duration,
};

use gtk::glib;

use super::preferences::PreferenceManager;
use crate::services::{
    background_index::{BackgroundReader, Models, ReaderStatus},
    meaning::{self, NameScope},
    meaning_model::{self, SentenceEmbedder},
    picture_text, text_recognition,
};

/// Leaves the first folder to load before any reading starts.
const START_DELAY: Duration = Duration::from_secs(5);

thread_local! {
    static SCHEDULED: Cell<bool> = const { Cell::new(false) };
}

/// One background reader and the settings that drive it.
pub(in crate::ui) struct ReaderSlot {
    reader: OnceLock<BackgroundReader>,
    start: fn() -> BackgroundReader,
    enabled: fn(&PreferenceManager) -> bool,
    folders: fn(&PreferenceManager) -> Vec<String>,
    /// Runs before the reader gets the settings.
    prepare: fn(&PreferenceManager),
}

pub(in crate::ui) static PICTURE_TEXT: ReaderSlot = ReaderSlot {
    reader: OnceLock::new(),
    start: start_picture_text,
    enabled: PreferenceManager::picture_text_search,
    folders: PreferenceManager::picture_text_folders,
    prepare: |_| {},
};

pub(in crate::ui) static MEANING: ReaderSlot = ReaderSlot {
    reader: OnceLock::new(),
    start: start_meaning,
    enabled: PreferenceManager::meaning_search,
    folders: PreferenceManager::meaning_search_folders,
    prepare: share_search_scope,
};

fn start_picture_text() -> BackgroundReader {
    picture_text::start_reader(Models {
        directory: text_recognition::directory(),
        installed: text_recognition::is_installed,
    })
}

fn start_meaning() -> BackgroundReader {
    let directory = meaning_model::directory();
    meaning::install_query_embedder(Arc::new(SentenceEmbedder::new(directory.clone())));
    meaning::start_reader(
        Models {
            directory: directory.clone(),
            installed: meaning_model::is_installed,
        },
        Arc::new(SentenceEmbedder::new(directory)),
    )
}

/// Names are read where the search window looks, with its exclusions.
fn share_search_scope(manager: &PreferenceManager) {
    meaning::store().set_name_scope(NameScope {
        roots: super::window::global_search_roots(),
        exclusions: manager.search_exclusions(),
    });
}

impl ReaderSlot {
    fn reader(&self) -> &BackgroundReader {
        self.reader.get_or_init(self.start)
    }

    /// Sends the current settings to the reader; turning the feature off
    /// deletes what it stored.
    pub(in crate::ui) fn apply(&self, manager: &PreferenceManager) {
        (self.prepare)(manager);
        let folders = (self.folders)(manager)
            .into_iter()
            .map(PathBuf::from)
            .filter(|folder| folder.is_absolute())
            .collect();
        self.reader().configure((self.enabled)(manager), folders);
    }

    pub(in crate::ui) fn status(&self) -> ReaderStatus {
        self.reader
            .get()
            .map_or(ReaderStatus::Off, BackgroundReader::status)
    }

    pub(in crate::ui) fn pause(&self) {
        self.reader().pause();
    }

    pub(in crate::ui) fn resume(&self) {
        self.reader().resume();
    }
}

/// Once per process. With a feature off, its reader only makes sure nothing
/// is left from an earlier session.
pub(in crate::ui) fn start_after_first_window(manager: &Rc<PreferenceManager>) {
    if SCHEDULED.replace(true) {
        return;
    }
    let manager = Rc::downgrade(manager);
    glib::timeout_add_local_once(START_DELAY, move || {
        if let Some(manager) = manager.upgrade() {
            PICTURE_TEXT.apply(&manager);
            MEANING.apply(&manager);
        }
    });
}
