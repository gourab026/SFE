// SPDX-License-Identifier: MIT

//! Files the user wants only for some days. When the time is up they go to the Trash,
//! unless they changed: then someone still works with them.

use std::{fs, os::unix::fs::MetadataExt, path::Path};

use serde::{Deserialize, Serialize};

pub const MAX_FILES: usize = 1_000;

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct KeepList {
    files: Vec<Kept>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Kept {
    path: String,
    /// Seconds since 1970.
    until: i64,
    /// The file as it was when it was marked.
    seen: Seen,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Seen {
    size: u64,
    modified: i64,
    modified_nanoseconds: i64,
    file: u64,
}

fn look(path: &Path) -> Option<Seen> {
    let metadata = fs::symlink_metadata(path).ok()?;
    metadata.is_file().then(|| Seen {
        size: metadata.len(),
        modified: metadata.mtime(),
        modified_nanoseconds: metadata.mtime_nsec(),
        file: metadata.ino(),
    })
}

impl KeepList {
    /// `false` for what isn't a file, a name that isn't text, or a full list.
    pub fn add(&mut self, path: &Path, until: i64) -> bool {
        let (Some(text), Some(seen)) = (path.to_str(), look(path)) else {
            return false;
        };
        self.remove(path);
        if self.files.len() >= MAX_FILES {
            return false;
        }
        self.files.push(Kept {
            path: text.to_owned(),
            until,
            seen,
        });
        true
    }

    pub fn remove(&mut self, path: &Path) -> bool {
        let before = self.files.len();
        self.files.retain(|kept| Path::new(&kept.path) != path);
        self.files.len() != before
    }

    pub fn has(&self, path: &Path) -> bool {
        self.files.iter().any(|kept| Path::new(&kept.path) == path)
    }

    pub fn is_due(&self, now: i64) -> bool {
        self.files.iter().any(|kept| kept.until <= now)
    }

    /// Takes the files whose time is up off the list and returns those to put in the
    /// Trash. One on a drive that is away stays listed until the drive is back.
    pub fn take_due(&mut self, now: i64) -> Vec<String> {
        let mut due = Vec::new();
        self.files.retain(|kept| {
            let path = Path::new(&kept.path);
            if kept.until > now {
                return true;
            }
            let seen = look(path);
            if seen.is_none() && !path.parent().is_some_and(Path::is_dir) {
                return true;
            }
            if seen.as_ref() == Some(&kept.seen) {
                due.push(kept.path.clone());
            }
            false
        });
        due
    }
}

#[cfg(test)]
mod tests;
