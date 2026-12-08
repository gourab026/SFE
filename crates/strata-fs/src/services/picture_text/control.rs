// SPDX-License-Identifier: MIT

//! Reading pictures for the background reader: one sandboxed helper per picture.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
    time::Duration,
};

use strata_preview::sandbox::helper_text::{ReadFailure, read_picture_text};

use super::{BackgroundReader, PassEnd, PictureTextStore, Progress, ReaderStatus, Reading, store};
use crate::services::background_index::{IndexPass, Models, rest};

const PAUSE_BETWEEN_PICTURES: Duration = Duration::from_millis(200);

/// The reader that keeps the stored picture text current.
pub fn start_reader(models: Models) -> BackgroundReader {
    BackgroundReader::start(
        "sfe-picture-text",
        PicturePass {
            store: store(),
            models,
        },
    )
}

struct PicturePass {
    store: &'static PictureTextStore,
    models: Models,
}

impl PicturePass {
    fn installed(&self) -> bool {
        self.models.are_installed()
    }

    fn read(
        &self,
        picture: &Path,
        stop: &AtomicBool,
        stopped_because: &mut Option<ReaderStatus>,
    ) -> Reading {
        if !self.installed() {
            *stopped_because = Some(ReaderStatus::NeedsModels);
            return Reading::Stop;
        }
        let reading = match read_picture_text(&self.models.directory, picture, stop) {
            Ok(text) => Reading::Text(text),
            Err(ReadFailure::Unreadable(detail)) => {
                tracing::debug!(%detail, "a picture's text could not be read");
                Reading::Unreadable
            }
            Err(ReadFailure::Cancelled) => return Reading::Stop,
            Err(ReadFailure::Unavailable(reason)) => {
                *stopped_because = Some(ReaderStatus::Unavailable(reason));
                return Reading::Stop;
            }
        };
        rest(stop, PAUSE_BETWEEN_PICTURES);
        reading
    }
}

impl IndexPass for PicturePass {
    fn enable(&self) {
        self.store.enable();
    }

    fn disable_and_clear(&self) -> io::Result<()> {
        self.store.disable_and_clear()
    }

    fn retain_folders(&self, folders: &[PathBuf]) -> io::Result<()> {
        self.store.retain_folders(folders)
    }

    fn try_lock_reading(&self) -> io::Result<Option<fs::File>> {
        self.store.try_lock_reading()
    }

    fn count(&self) -> usize {
        self.store.picture_count()
    }

    fn ready(&self) -> Result<(), ReaderStatus> {
        if self.installed() {
            Ok(())
        } else {
            Err(ReaderStatus::NeedsModels)
        }
    }

    fn run(
        &self,
        folders: &[PathBuf],
        stop: &AtomicBool,
        progress: &mut dyn FnMut(Progress),
        stopped_because: &mut Option<ReaderStatus>,
    ) -> PassEnd {
        self.store.run_pass(
            folders,
            stop,
            |picture| self.read(picture, stop, stopped_because),
            progress,
        )
    }
}
