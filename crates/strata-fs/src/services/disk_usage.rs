// SPDX-License-Identifier: MIT

//! What fills a folder or a drive: the space every folder and large file takes on disk.

use std::{
    collections::HashSet,
    ffi::{OsStr, OsString},
    fs, io,
    os::unix::{
        ffi::OsStrExt,
        fs::{DirEntryExt, MetadataExt},
    },
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

/// Anything smaller is counted with its folder's other small items.
const LISTED_BYTES: u64 = 1024 * 1024;
const PROGRESS_INTERVAL: usize = 2_000;

/// One folder or file and the space it takes, counting everything inside it.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Item {
    pub name: OsString,
    pub bytes: u64,
    pub is_directory: bool,
    /// Listed items inside, largest first.
    pub items: Vec<Item>,
    pub smaller: Smaller,
}

/// The items of a folder that are too small to list.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Smaller {
    pub count: usize,
    pub bytes: u64,
}

impl Item {
    /// The folder at `path`, given as the names below this one.
    pub fn at(&self, path: &[OsString]) -> Option<&Self> {
        path.iter().try_fold(self, |folder, name| {
            folder
                .items
                .iter()
                .find(|item| item.is_directory && item.name == *name)
        })
    }
}

#[derive(Debug, Default, Eq, PartialEq)]
pub struct Report {
    pub root: Item,
    pub files: usize,
    pub unreadable: usize,
    /// Folders on other drives, which are left out.
    pub other_drives: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Progress {
    pub files: usize,
    pub bytes: u64,
}

/// Measures `root` without following links or entering other filesystems. A file with
/// several names counts once. `None` when `cancel` is set.
pub fn scan(
    root: &Path,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(Progress),
) -> io::Result<Option<Report>> {
    let metadata = fs::metadata(root)?;
    fs::read_dir(root)?;
    let mut scan = Scan {
        device: metadata.dev(),
        linked: HashSet::new(),
        report: Report::default(),
        bytes: 0,
        cancel,
        progress,
    };
    let name = root.file_name().unwrap_or(OsStr::new("/")).to_owned();
    let Some(item) = scan.folder(root, name, &metadata) else {
        return Ok(None);
    };
    scan.report.root = item;
    Ok(Some(scan.report))
}

struct Scan<'a> {
    device: u64,
    linked: HashSet<u64>,
    report: Report,
    bytes: u64,
    cancel: &'a AtomicBool,
    progress: &'a mut dyn FnMut(Progress),
}

impl Scan<'_> {
    fn folder(&mut self, path: &Path, name: OsString, metadata: &fs::Metadata) -> Option<Item> {
        let mut folder = Item {
            name,
            bytes: allocated(metadata),
            is_directory: true,
            ..Item::default()
        };
        self.bytes += folder.bytes;
        // Collected first, so that deep trees do not hold a descriptor per level.
        let Ok(entries) = fs::read_dir(path).map(Iterator::collect::<Vec<_>>) else {
            self.report.unreadable += 1;
            return Some(folder);
        };
        for entry in entries {
            if self.cancel.load(Ordering::Relaxed) {
                return None;
            }
            let Ok(entry) = entry else {
                self.report.unreadable += 1;
                continue;
            };
            if let Some(item) = self.entry(&entry)? {
                folder.bytes += item.bytes;
                if item.bytes >= LISTED_BYTES {
                    folder.items.push(item);
                } else {
                    folder.smaller.count += 1;
                    folder.smaller.bytes += item.bytes;
                }
            }
        }
        folder
            .items
            .sort_by(|left, right| (right.bytes, &left.name).cmp(&(left.bytes, &right.name)));
        folder.items.shrink_to_fit();
        Some(folder)
    }

    /// `Some(None)` for something that does not count; `None` when cancelled.
    fn entry(&mut self, entry: &fs::DirEntry) -> Option<Option<Item>> {
        let Ok(metadata) = entry.metadata() else {
            self.report.unreadable += 1;
            return Some(None);
        };
        if metadata.is_dir() {
            if metadata.dev() != self.device {
                self.report.other_drives += 1;
                return Some(None);
            }
            return self
                .folder(&entry.path(), entry.file_name(), &metadata)
                .map(Some);
        }
        self.count_file();
        if metadata.nlink() > 1 && !self.linked.insert(entry.ino()) {
            return Some(None);
        }
        let bytes = allocated(&metadata);
        self.bytes += bytes;
        Some(Some(Item {
            name: entry.file_name(),
            bytes,
            ..Item::default()
        }))
    }

    fn count_file(&mut self) {
        self.report.files += 1;
        if self.report.files.is_multiple_of(PROGRESS_INTERVAL) {
            (self.progress)(Progress {
                files: self.report.files,
                bytes: self.bytes,
            });
        }
    }
}

/// `st_blocks` counts units of 512 bytes on every filesystem.
fn allocated(metadata: &fs::Metadata) -> u64 {
    metadata.blocks() * 512
}

/// `name` for the interface, with bytes that are not text replaced.
pub fn shown_name(name: &OsStr) -> String {
    String::from_utf8_lossy(name.as_bytes()).into_owned()
}

#[cfg(test)]
mod tests;
