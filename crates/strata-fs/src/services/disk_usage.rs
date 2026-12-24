// SPDX-License-Identifier: MIT

//! What fills a folder or a drive: the space every folder and large file takes on disk.

use std::{
    ffi::{OsStr, OsString},
    fs, io,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::Path,
    sync::atomic::AtomicBool,
};

mod walk;

pub(super) use walk::{Found, Walk};

/// Anything smaller is counted with its folder's other small items.
const LISTED_BYTES: u64 = 1024 * 1024;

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
    let (walk, metadata) = Walk::start(root, cancel, progress)?;
    let mut scan = Scan { walk };
    let name = root.file_name().unwrap_or(OsStr::new("/")).to_owned();
    let Some(item) = scan.folder(root, name, &metadata) else {
        return Ok(None);
    };
    Ok(Some(Report {
        root: item,
        files: scan.walk.files,
        unreadable: scan.walk.unreadable,
        other_drives: scan.walk.other_drives,
    }))
}

struct Scan<'a> {
    walk: Walk<'a>,
}

impl Scan<'_> {
    fn folder(&mut self, path: &Path, name: OsString, metadata: &fs::Metadata) -> Option<Item> {
        let mut folder = Item {
            name,
            bytes: allocated(metadata),
            is_directory: true,
            ..Item::default()
        };
        for entry in self.walk.open(path, metadata) {
            if self.walk.is_cancelled() {
                return None;
            }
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
        match self.walk.found(entry) {
            Some(Found::Folder(metadata)) => self
                .folder(&entry.path(), entry.file_name(), &metadata)
                .map(Some),
            Some(Found::File { bytes, .. }) => Some(Some(Item {
                name: entry.file_name(),
                bytes,
                ..Item::default()
            })),
            None => Some(None),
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
