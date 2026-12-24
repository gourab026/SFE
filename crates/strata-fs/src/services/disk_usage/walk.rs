// SPDX-License-Identifier: MIT

//! Reads a drive's folders by one set of rules: links are not followed, other
//! filesystems are left out, and a file with several names counts once.

use std::{
    collections::HashSet,
    fs, io,
    os::unix::fs::{DirEntryExt, MetadataExt},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

use super::{Progress, allocated};

const PROGRESS_INTERVAL: usize = 2_000;

pub(in crate::services) enum Found {
    Folder(fs::Metadata),
    File { metadata: fs::Metadata, bytes: u64 },
}

pub(in crate::services) struct Walk<'a> {
    pub(in crate::services) files: usize,
    pub(in crate::services) bytes: u64,
    pub(in crate::services) unreadable: usize,
    pub(in crate::services) other_drives: usize,
    device: u64,
    linked: HashSet<u64>,
    cancel: &'a AtomicBool,
    progress: &'a mut dyn FnMut(Progress),
}

impl<'a> Walk<'a> {
    /// Also returns what `root` itself is. An unreadable `root` is an error.
    pub(in crate::services) fn start(
        root: &Path,
        cancel: &'a AtomicBool,
        progress: &'a mut dyn FnMut(Progress),
    ) -> io::Result<(Self, fs::Metadata)> {
        let metadata = fs::metadata(root)?;
        fs::read_dir(root)?;
        let walk = Self {
            files: 0,
            bytes: 0,
            unreadable: 0,
            other_drives: 0,
            device: metadata.dev(),
            linked: HashSet::new(),
            cancel,
            progress,
        };
        Ok((walk, metadata))
    }

    pub(in crate::services) fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// Counts the folder itself and lists what is in it. The list is complete before it
    /// is used, so that deep trees do not hold a descriptor per level.
    pub(in crate::services) fn open(
        &mut self,
        path: &Path,
        metadata: &fs::Metadata,
    ) -> Vec<fs::DirEntry> {
        self.bytes += allocated(metadata);
        let Ok(entries) = fs::read_dir(path) else {
            self.unreadable += 1;
            return Vec::new();
        };
        let mut readable = Vec::new();
        for entry in entries {
            match entry {
                Ok(entry) => readable.push(entry),
                Err(_) => self.unreadable += 1,
            }
        }
        readable
    }

    /// `None` for something that does not count.
    pub(in crate::services) fn found(&mut self, entry: &fs::DirEntry) -> Option<Found> {
        let Ok(metadata) = entry.metadata() else {
            self.unreadable += 1;
            return None;
        };
        if metadata.is_dir() {
            if metadata.dev() != self.device {
                self.other_drives += 1;
                return None;
            }
            return Some(Found::Folder(metadata));
        }
        self.count_file();
        if metadata.nlink() > 1 && !self.linked.insert(entry.ino()) {
            return None;
        }
        let bytes = allocated(&metadata);
        self.bytes += bytes;
        Some(Found::File { metadata, bytes })
    }

    fn count_file(&mut self) {
        self.files += 1;
        if self.files.is_multiple_of(PROGRESS_INTERVAL) {
            (self.progress)(Progress {
                files: self.files,
                bytes: self.bytes,
            });
        }
    }
}
