// SPDX-License-Identifier: MIT

//! Finds files with identical content under a folder: grouped by size, then by a
//! hash of their first 64 KiB, then by a hash of the whole file.

use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{self, Read},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use ring::digest;

const HEAD_BYTES: u64 = 64 * 1024;
const CHUNK_BYTES: usize = 128 * 1024;
pub const MAX_GROUPS: usize = 500;

/// One copy as the scan saw it, so a later change can be noticed before trashing it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Copy {
    pub path: PathBuf,
    pub size: u64,
    modified: (i64, i64),
    identity: (u64, u64),
}

impl Copy {
    fn from_metadata(path: PathBuf, metadata: &fs::Metadata) -> Self {
        Self {
            path,
            size: metadata.len(),
            modified: (metadata.mtime(), metadata.mtime_nsec()),
            identity: (metadata.dev(), metadata.ino()),
        }
    }

    pub fn modified_seconds(&self) -> i64 {
        self.modified.0
    }

    /// The same regular file, unchanged since the scan.
    pub fn unchanged(&self) -> bool {
        fs::symlink_metadata(&self.path).is_ok_and(|metadata| {
            metadata.file_type().is_file()
                && Self::from_metadata(self.path.clone(), &metadata) == *self
        })
    }
}

#[derive(Clone, Debug)]
pub struct Group {
    pub size: u64,
    pub copies: Vec<Copy>,
}

impl Group {
    /// Space freed by keeping one copy.
    pub fn wasted(&self) -> u64 {
        self.size * (self.copies.len() as u64 - 1)
    }
}

#[derive(Debug, Default)]
pub struct Report {
    /// Most wasted space first.
    pub groups: Vec<Group>,
    /// More groups were found than [`MAX_GROUPS`].
    pub truncated: bool,
    /// Files or folders that could not be read.
    pub unreadable: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    Listing { files: usize },
    Comparing { done: usize, total: usize },
}

/// Scans `root` without following links or entering other filesystems, skipping
/// empty files and hidden files and folders. `None` when `cancel` is set.
pub fn scan(
    root: &Path,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(Progress),
) -> Option<Report> {
    let mut report = Report::default();
    let files = list(root, cancel, &mut report.unreadable, progress)?;
    let mut by_size: HashMap<u64, Vec<Copy>> = HashMap::new();
    for copy in files {
        by_size.entry(copy.size).or_default().push(copy);
    }
    let candidates: Vec<Vec<Copy>> = by_size
        .into_values()
        .filter(|copies| copies.len() > 1)
        .collect();
    let total = candidates.iter().map(Vec::len).sum();
    let mut comparing = Comparing {
        cancel,
        progress,
        done: 0,
        total,
        unreadable: 0,
    };
    let mut groups = Vec::new();
    for copies in candidates {
        for same_head in comparing.split(copies, Some(HEAD_BYTES))? {
            if same_head[0].size <= HEAD_BYTES {
                groups.push(same_head);
            } else {
                groups.extend(comparing.split(same_head, None)?);
            }
        }
    }
    report.unreadable += comparing.unreadable;
    let mut groups: Vec<Group> = groups
        .into_iter()
        .map(|mut copies| {
            copies.sort_by(|left, right| left.path.cmp(&right.path));
            Group {
                size: copies[0].size,
                copies,
            }
        })
        .collect();
    groups.sort_by(|left, right| {
        right
            .wasted()
            .cmp(&left.wasted())
            .then_with(|| left.copies[0].path.cmp(&right.copies[0].path))
    });
    report.truncated = groups.len() > MAX_GROUPS;
    groups.truncate(MAX_GROUPS);
    report.groups = groups;
    Some(report)
}

/// Whether some group would lose every copy if `chosen` went to the Trash.
pub fn takes_every_copy(groups: &[Group], chosen: &HashSet<PathBuf>) -> bool {
    groups
        .iter()
        .any(|group| group.copies.iter().all(|copy| chosen.contains(&copy.path)))
}

fn is_hidden(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.as_encoded_bytes().starts_with(b"."))
}

pub(super) fn list(
    root: &Path,
    cancel: &AtomicBool,
    unreadable: &mut usize,
    progress: &mut dyn FnMut(Progress),
) -> Option<Vec<Copy>> {
    let Ok(device) = fs::symlink_metadata(root).map(|metadata| metadata.dev()) else {
        *unreadable += 1;
        return Some(Vec::new());
    };
    let mut seen = HashSet::new();
    let mut files = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let Ok(entries) = fs::read_dir(&folder) else {
            *unreadable += 1;
            continue;
        };
        for entry in entries {
            let Ok(entry) = entry else {
                *unreadable += 1;
                continue;
            };
            let path = entry.path();
            if is_hidden(&path) {
                continue;
            }
            let Ok(metadata) = fs::symlink_metadata(&path) else {
                *unreadable += 1;
                continue;
            };
            if metadata.dev() != device {
                continue;
            }
            if metadata.is_dir() {
                folders.push(path);
            } else if metadata.is_file()
                && metadata.len() > 0
                && seen.insert((metadata.dev(), metadata.ino()))
            {
                files.push(Copy::from_metadata(path, &metadata));
                if files.len() % 256 == 0 {
                    progress(Progress::Listing { files: files.len() });
                }
            }
        }
    }
    progress(Progress::Listing { files: files.len() });
    Some(files)
}

struct Comparing<'a> {
    cancel: &'a AtomicBool,
    progress: &'a mut dyn FnMut(Progress),
    done: usize,
    total: usize,
    unreadable: usize,
}

impl Comparing<'_> {
    /// Splits same-size copies by the hash of their first `limit` bytes, or all of
    /// them; groups of one are dropped.
    fn split(&mut self, copies: Vec<Copy>, limit: Option<u64>) -> Option<Vec<Vec<Copy>>> {
        let mut by_hash: HashMap<Vec<u8>, Vec<Copy>> = HashMap::new();
        for copy in copies {
            match hash(&copy.path, limit, self.cancel) {
                Ok(Some(hash)) => by_hash.entry(hash).or_default().push(copy),
                Ok(None) => return None,
                Err(_) => self.unreadable += 1,
            }
            if limit.is_some() {
                self.done += 1;
                (self.progress)(Progress::Comparing {
                    done: self.done,
                    total: self.total,
                });
            }
        }
        Some(
            by_hash
                .into_values()
                .filter(|copies| copies.len() > 1)
                .collect(),
        )
    }
}

/// `Ok(None)` when cancelled.
fn hash(path: &Path, limit: Option<u64>, cancel: &AtomicBool) -> io::Result<Option<Vec<u8>>> {
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_NOCTTY)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut reader = file.take(limit.unwrap_or(u64::MAX));
    let mut context = digest::Context::new(&digest::SHA256);
    let mut buffer = vec![0; CHUNK_BYTES];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        context.update(&buffer[..read]);
    }
    Ok(Some(context.finish().as_ref().to_vec()))
}

#[cfg(test)]
mod tests;
