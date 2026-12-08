// SPDX-License-Identifier: MIT

//! Shared parts of the opt-in indexes that read files in the background: a
//! private index file, the folder walk and the reader thread.

use std::{
    collections::HashSet,
    fs, io,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant, UNIX_EPOCH},
};

mod reader;
pub use reader::{BackgroundReader, IndexPass, ReaderStatus};

const LOCK_NAME: &str = "reading.lock";
const STOP_POLL: Duration = Duration::from_millis(20);

#[derive(Debug, Eq, PartialEq)]
pub enum PassEnd {
    Finished,
    Stopped,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Progress {
    pub read: usize,
    pub total: usize,
}

/// Downloaded models and how to tell they are installed.
#[derive(Clone)]
pub struct Models {
    pub directory: PathBuf,
    pub installed: fn(&Path) -> bool,
}

impl Models {
    pub fn are_installed(&self) -> bool {
        (self.installed)(&self.directory)
    }
}

/// An index file in a folder of its own, kept owner-only (0700), written
/// owner-only (0600).
pub struct PrivateIndex {
    file: PathBuf,
}

impl PrivateIndex {
    pub fn new(file: PathBuf) -> Self {
        Self { file }
    }

    /// The file in the user's cache folder, under `sfe/<folder>/`.
    pub fn in_cache(folder: &str, name: &str) -> Self {
        Self::new(
            glib::user_cache_dir()
                .join(strata_core::product::DIR_NAME)
                .join(folder)
                .join(name),
        )
    }

    /// A missing or oversized file reads as `None`.
    pub fn read(&self, max_bytes: u64) -> Option<Vec<u8>> {
        strata_core::storage::read_untrusted(&self.file, max_bytes).ok()
    }

    pub fn write(&self, bytes: &[u8]) -> io::Result<()> {
        self.folder()?;
        strata_core::storage::atomic_write(&self.file, bytes)
    }

    /// Deletes the file, its lock and its folder; what is already gone is fine.
    pub fn delete(&self) -> io::Result<()> {
        let removed = match fs::remove_file(&self.file) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        };
        if let Some(folder) = self.file.parent() {
            let _ = fs::remove_file(folder.join(LOCK_NAME));
            let _ = fs::remove_dir(folder);
        }
        removed
    }

    /// Held while a pass runs, so a second SFE process does not read the same
    /// files. `None` while another process holds it.
    pub fn try_lock_reading(&self) -> io::Result<Option<fs::File>> {
        let lock = fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .mode(0o600)
            .open(self.folder()?.join(LOCK_NAME))?;
        match lock.try_lock() {
            Ok(()) => Ok(Some(lock)),
            Err(fs::TryLockError::WouldBlock) => Ok(None),
            Err(fs::TryLockError::Error(error)) => Err(error),
        }
    }

    /// The index's own folder, created owner-only and kept so.
    fn folder(&self) -> io::Result<&Path> {
        let folder = self
            .file
            .parent()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "index has no folder"))?;
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(folder)?;
        fs::set_permissions(folder, fs::Permissions::from_mode(0o700))?;
        Ok(folder)
    }

    #[cfg(test)]
    pub(crate) fn path(&self) -> &Path {
        &self.file
    }
}

/// A file a walk found, with what tells whether it changed.
pub struct Found {
    pub path: PathBuf,
    pub size: u64,
    pub modified: u64,
}

/// Which files a walk keeps and how far it goes.
pub struct Walk<'a> {
    pub accept: &'a dyn Fn(&Path, u64) -> bool,
    pub max_files: usize,
    pub max_depth: usize,
}

/// Files in `folders` that `walk.accept` takes, without following links or
/// entering hidden folders. Paths that are not UTF-8 are left out.
pub fn find_files(folders: &[PathBuf], stop: &AtomicBool, walk: &Walk<'_>) -> Vec<Found> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    for folder in folders {
        let mut pending = vec![(folder.clone(), 0)];
        while let Some((directory, depth)) = pending.pop() {
            if stop.load(Ordering::Relaxed) || found.len() >= walk.max_files {
                return found;
            }
            let Ok(entries) = fs::read_dir(&directory) else {
                continue;
            };
            for entry in entries.flatten() {
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if entry.file_name().as_encoded_bytes().starts_with(b".") {
                    continue;
                }
                let path = entry.path();
                if kind.is_dir() {
                    if depth < walk.max_depth {
                        pending.push((path, depth + 1));
                    }
                } else if kind.is_file()
                    && path.to_str().is_some()
                    && let Ok(metadata) = entry.metadata()
                    && (walk.accept)(&path, metadata.len())
                    && seen.insert(path.clone())
                {
                    found.push(Found {
                        path,
                        size: metadata.len(),
                        modified: modified_nanos(&metadata),
                    });
                }
            }
        }
    }
    found
}

pub fn has_extension(path: &Path, known: &[&str]) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            known
                .iter()
                .any(|candidate| extension.eq_ignore_ascii_case(candidate))
        })
}

pub fn modified_nanos(metadata: &fs::Metadata) -> u64 {
    metadata
        .modified()
        .ok()
        .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| {
            u64::try_from(since.as_nanos()).unwrap_or(u64::MAX)
        })
}

/// Leaves the processor to other work for `pause`, or less if `stop` is set.
pub fn rest(stop: &AtomicBool, pause: Duration) {
    let until = Instant::now() + pause;
    while Instant::now() < until && !stop.load(Ordering::Relaxed) {
        std::thread::sleep(STOP_POLL);
    }
}

#[cfg(test)]
mod tests;
