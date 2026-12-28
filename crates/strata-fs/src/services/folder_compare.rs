// SPDX-License-Identifier: MIT

//! Compares two folders file by file, so that only what differs has to be copied.

use std::{
    cmp::Ordering as TimeOrder,
    collections::BTreeMap,
    ffi::OsString,
    fs::{self, File, Metadata},
    io::{self, Read},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use strata_core::storage::{FileStamp, stamp_of};

const CHUNK_BYTES: usize = 128 * 1024;
pub const MAX_DIFFERENCES: usize = 1_000;
const PROGRESS_INTERVAL: usize = 200;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Side {
    Left,
    Right,
}

impl Side {
    pub const fn other(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }

    const fn index(self) -> usize {
        self as usize
    }
}

/// Something that is not the same in both folders. A folder that only one side has
/// is one difference, whatever is inside.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Difference {
    /// The path below either folder.
    pub path: PathBuf,
    pub is_directory: bool,
    found: [Option<Found>; 2],
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Found {
    bytes: u64,
    modified: (i64, i64),
    stamp: FileStamp,
}

/// What copying a difference would do on the other side.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Effect {
    Adds,
    ReplacesOlder,
    /// Also when both have the same date.
    ReplacesNewer,
}

impl Difference {
    /// `None` when the `from` side does not have it.
    pub fn effect(&self, from: Side) -> Option<Effect> {
        let source = self.found[from.index()]?;
        Some(match self.found[from.other().index()] {
            None => Effect::Adds,
            Some(target) => match source.modified.cmp(&target.modified) {
                TimeOrder::Greater => Effect::ReplacesOlder,
                TimeOrder::Less | TimeOrder::Equal => Effect::ReplacesNewer,
            },
        })
    }

    pub fn bytes(&self, side: Side) -> u64 {
        self.found[side.index()].map_or(0, |found| found.bytes)
    }

    /// Whether both sides are still as they were compared.
    pub fn unchanged(&self, folders: [&Path; 2]) -> bool {
        folders.iter().zip(self.found).all(|(folder, found)| {
            fs::symlink_metadata(folder.join(&self.path))
                .ok()
                .map(|metadata| stamp_of(&metadata))
                == found.map(|found| found.stamp)
        })
    }
}

#[derive(Debug, Default, Eq, PartialEq)]
pub struct Report {
    /// By path.
    pub differences: Vec<Difference>,
    /// More were found than [`MAX_DIFFERENCES`].
    pub truncated: bool,
    /// Files that are the same in both folders.
    pub same: usize,
    /// Names that are a file on one side and a folder or a link on the other.
    pub clashes: usize,
    pub unreadable: usize,
}

/// Compares contents wherever sizes match and dates do not. Links are compared by their
/// target and never followed. `Ok(None)` when `cancel` is set.
pub fn compare(
    folders: [&Path; 2],
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(usize),
) -> io::Result<Option<Report>> {
    for folder in folders {
        fs::read_dir(folder)?;
    }
    let mut run = Run {
        folders,
        cancel,
        progress,
        checked: 0,
        report: Report::default(),
    };
    Ok(run.folder(Path::new("")).map(|()| run.report))
}

/// Whether one folder is the other or lies inside it.
pub fn overlap(left: &Path, right: &Path) -> bool {
    let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let (left, right) = (real(left), real(right));
    left.starts_with(&right) || right.starts_with(&left)
}

struct Run<'a> {
    folders: [&'a Path; 2],
    cancel: &'a AtomicBool,
    progress: &'a mut dyn FnMut(usize),
    checked: usize,
    report: Report,
}

impl Run<'_> {
    /// `None` when cancelled, or once there are too many differences to show.
    fn folder(&mut self, path: &Path) -> Option<()> {
        for (name, [left, right]) in self.entries(path) {
            if self.cancel.load(Ordering::Relaxed) {
                return None;
            }
            self.checked += 1;
            if self.checked.is_multiple_of(PROGRESS_INTERVAL) {
                (self.progress)(self.checked);
            }
            let path = path.join(name);
            match (left, right) {
                (Some(left), Some(right)) => self.pair(&path, &left, &right)?,
                (left, right) => self.record(&path, [left.as_ref(), right.as_ref()]),
            }
            if self.report.truncated {
                return Some(());
            }
        }
        Some(())
    }

    fn entries(&mut self, path: &Path) -> BTreeMap<OsString, [Option<Metadata>; 2]> {
        let mut entries: BTreeMap<OsString, [Option<Metadata>; 2]> = BTreeMap::new();
        let mut hidden = Vec::new();
        for (side, folder) in self.folders.into_iter().enumerate() {
            let Ok(listing) = fs::read_dir(folder.join(path)) else {
                // Without one listing, everything in the other would look new.
                self.report.unreadable += 1;
                return BTreeMap::new();
            };
            for entry in listing {
                match entry.map(|entry| (entry.file_name(), entry.metadata())) {
                    Ok((name, Ok(metadata))) => {
                        entries.entry(name).or_default()[side] = Some(metadata);
                    }
                    Ok((name, Err(_))) => {
                        self.report.unreadable += 1;
                        hidden.push(name);
                    }
                    Err(_) => self.report.unreadable += 1,
                }
            }
        }
        for name in hidden {
            entries.remove(&name);
        }
        entries
    }

    fn pair(&mut self, path: &Path, left: &Metadata, right: &Metadata) -> Option<()> {
        if left.is_dir() && right.is_dir() {
            return self.folder(path);
        }
        if left.file_type() != right.file_type() {
            self.report.clashes += 1;
            return Some(());
        }
        let same = if left.is_file() {
            self.same_files(path, left, right)
        } else if left.is_symlink() {
            self.same_links(path)
        } else {
            Ok(Some(true))
        };
        match same {
            Ok(Some(true)) => self.report.same += 1,
            Ok(Some(false)) => self.record(path, [Some(left), Some(right)]),
            Ok(None) => return None,
            Err(_) => self.report.unreadable += 1,
        }
        Some(())
    }

    fn same_links(&self, path: &Path) -> io::Result<Option<bool>> {
        let [left, right] = self.folders.map(|folder| fs::read_link(folder.join(path)));
        Ok(Some(left? == right?))
    }

    fn same_files(
        &self,
        path: &Path,
        left: &Metadata,
        right: &Metadata,
    ) -> io::Result<Option<bool>> {
        if left.len() != right.len() {
            return Ok(Some(false));
        }
        if left.modified()? == right.modified()? {
            return Ok(Some(true));
        }
        let [left, right] = self.folders.map(|folder| File::open(folder.join(path)));
        same_bytes(left?, right?, self.cancel)
    }

    fn record(&mut self, path: &Path, found: [Option<&Metadata>; 2]) {
        let supported =
            |metadata: &&Metadata| metadata.is_dir() || metadata.is_file() || metadata.is_symlink();
        let Some(any) = found.iter().flatten().find(|found| supported(found)) else {
            return;
        };
        if self.report.differences.len() == MAX_DIFFERENCES {
            self.report.truncated = true;
            return;
        }
        self.report.differences.push(Difference {
            path: path.to_path_buf(),
            is_directory: any.is_dir(),
            found: found.map(|found| found.map(Found::of)),
        });
    }
}

impl Found {
    fn of(metadata: &Metadata) -> Self {
        use std::os::unix::fs::MetadataExt;
        Self {
            bytes: if metadata.is_dir() { 0 } else { metadata.len() },
            modified: (metadata.mtime(), metadata.mtime_nsec()),
            stamp: stamp_of(metadata),
        }
    }
}

pub(crate) fn same_bytes(left: File, right: File, cancel: &AtomicBool) -> io::Result<Option<bool>> {
    let (mut left_chunk, mut right_chunk) = (Vec::new(), Vec::new());
    let limit = CHUNK_BYTES as u64;
    let (mut left, mut right) = (left, right);
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        left_chunk.clear();
        right_chunk.clear();
        left.by_ref().take(limit).read_to_end(&mut left_chunk)?;
        right.by_ref().take(limit).read_to_end(&mut right_chunk)?;
        if left_chunk != right_chunk {
            return Ok(Some(false));
        }
        if left_chunk.is_empty() {
            return Ok(Some(true));
        }
    }
}

#[cfg(test)]
mod tests;
