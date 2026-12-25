// SPDX-License-Identifier: MIT

//! Keeps what a removable drive has yet to store within about a second of writing. A copy
//! otherwise fills the page cache at once, then seems stuck for as long as the drive needs
//! to catch up, and an unplugged drive loses far more than the progress suggested.

use std::{
    collections::HashMap,
    ffi::OsStr,
    os::fd::{AsFd, BorrowedFd, OwnedFd},
    sync::{Arc, Mutex, OnceLock},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use rustix::io::Errno;

use super::{Failure, Mount, lock};
use crate::adapters::{
    local_operations::fs_ops::{Entry, FsOps, fs},
    volume::MountKey,
};

const FIRST_WINDOW: u64 = 4 << 20;
const LARGEST_WINDOW: u64 = 256 << 20;
const TIME_PER_WINDOW: Duration = Duration::from_millis(500);

type Paced = Option<Arc<Mutex<Pace>>>;

/// One operation's drives; those that are not removable have no pace.
#[derive(Clone, Default)]
pub(in crate::adapters::local_operations) struct Paces(Arc<Mutex<HashMap<MountKey, Paced>>>);

impl Paces {
    /// Counts `bytes` written beneath `dir`, waiting for the window before last once another
    /// is full.
    pub(super) fn wrote(
        &self,
        fs: &'static dyn FsOps,
        (key, dir): (MountKey, BorrowedFd<'_>),
        bytes: u64,
    ) -> Result<(), Errno> {
        let pace = lock(&self.0)
            .entry(key)
            .or_insert_with(|| fs.removable(dir).then(Arc::default))
            .clone();
        // Held while waiting, so other workers cannot run ahead meanwhile.
        pace.map_or(Ok(()), |pace| lock(&pace).wrote(fs, dir, bytes))
    }

    /// Waits for what is still being stored and lets go of the drives, so they can be unmounted.
    pub(in crate::adapters::local_operations) async fn finish(&self) {
        let paces = self.clone();
        let _ = gio::spawn_blocking(move || paces.join()).await;
    }

    fn join(&self) {
        let paces = std::mem::take(&mut *lock(&self.0));
        for pace in paces.into_values().flatten() {
            if let Some((_, syncing)) = lock(&pace).syncing.take() {
                let _ = syncing.join();
            }
        }
    }
}

/// The pace of files GIO writes into one local folder, whose progress reports cannot fail.
pub(in crate::adapters::local_operations) struct FolderPace {
    paces: Paces,
    key: MountKey,
    dir: OwnedFd,
    failed: OnceLock<Errno>,
}

impl FolderPace {
    pub(in crate::adapters::local_operations) fn new(paces: Paces, dir: OwnedFd) -> Self {
        Self {
            key: Mount::new(fs(), dir.as_fd()).key,
            paces,
            dir,
            failed: OnceLock::new(),
        }
    }

    pub(in crate::adapters::local_operations) fn wrote(&self, bytes: u64) {
        if self.failed.get().is_none()
            && let Err(error) = self.paces.wrote(fs(), (self.key, self.dir.as_fd()), bytes)
        {
            let _ = self.failed.set(error);
        }
    }

    pub(in crate::adapters::local_operations) fn failure(
        &self,
        name: &OsStr,
    ) -> Option<glib::Error> {
        let error = *self.failed.get()?;
        Some(Failure::Target(error).into_error(name))
    }
}

struct Pace {
    window: u64,
    unsynced: u64,
    /// Kept open, as a flush reports only the write errors since its folder was opened.
    folder: Option<Arc<OwnedFd>>,
    syncing: Option<(u64, JoinHandle<Result<Duration, Errno>>)>,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            window: FIRST_WINDOW,
            unsynced: 0,
            folder: None,
            syncing: None,
        }
    }
}

impl Pace {
    fn wrote(
        &mut self,
        fs: &'static dyn FsOps,
        dir: BorrowedFd<'_>,
        bytes: u64,
    ) -> Result<(), Errno> {
        if self.folder.is_none() {
            let name = OsStr::new(".");
            self.folder = fs.open_dir(Entry { dir, name }).ok().map(Arc::new);
        }
        self.unsynced = self.unsynced.saturating_add(bytes);
        if self.unsynced < self.window {
            return Ok(());
        }
        if let Some((synced, syncing)) = self.syncing.take()
            && let Ok(took) = syncing.join()
        {
            self.window = next_window(self.window, synced, took?);
        }
        let written = std::mem::take(&mut self.unsynced);
        // A folder that cannot be read leaves the pace to the kernel.
        let Some(folder) = self.folder.clone() else {
            return Ok(());
        };
        // On its own thread, so the source is read while the drive writes.
        let syncing = thread::Builder::new()
            .name("strata-pace".to_owned())
            .spawn(move || {
                let started = Instant::now();
                fs.sync_fs(folder.as_fd())?;
                Ok(started.elapsed())
            });
        self.syncing = syncing.ok().map(|syncing| (written, syncing));
        Ok(())
    }
}

fn next_window(window: u64, synced: u64, took: Duration) -> u64 {
    let took = took.as_millis().max(1);
    let fitting = u128::from(synced) * TIME_PER_WINDOW.as_millis() / took;
    u64::try_from(fitting)
        .unwrap_or(LARGEST_WINDOW)
        .min(window.saturating_mul(4))
        .clamp(FIRST_WINDOW, LARGEST_WINDOW)
}

#[cfg(test)]
mod tests;
