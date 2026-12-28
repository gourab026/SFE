// SPDX-License-Identifier: MIT

//! Earlier versions of an item in the snapshots its own drive keeps: Btrfs ones made
//! by Snapper or alike, and ZFS ones. Only reads.

use std::{
    ffi::OsString,
    fs::{self, Metadata},
    io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

pub const MAX_VERSIONS: usize = 200;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Version {
    pub path: PathBuf,
    /// The snapshot, as its maker named it.
    pub snapshot: OsString,
    pub modified: i64,
    pub size: u64,
    pub is_folder: bool,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Found {
    /// Newest first, without versions that equal the one after them.
    pub versions: Vec<Version>,
    /// The system keeps the snapshots from this user.
    pub denied: bool,
}

/// A folder of snapshots, and the folder each of them shows.
struct Store {
    snapshots: PathBuf,
    of: PathBuf,
}

/// The nearest snapshots above `path`.
fn store_for(path: &Path) -> Option<Store> {
    path.ancestors().skip(1).find_map(|folder| {
        [".snapshots", ".zfs/snapshot"]
            .into_iter()
            .map(|name| folder.join(name))
            .find(|snapshots| snapshots.is_dir())
            .map(|snapshots| Store {
                snapshots,
                of: folder.to_path_buf(),
            })
    })
}

pub fn may_have_versions(path: &Path) -> bool {
    store_for(path).is_some()
}

pub fn versions_of(path: &Path) -> Found {
    let mut found = Found::default();
    let Some(store) = store_for(path) else {
        return found;
    };
    let Ok(inside) = path.strip_prefix(&store.of) else {
        return found;
    };
    let current = fs::symlink_metadata(path).ok();
    let snapshots = match fs::read_dir(&store.snapshots) {
        Ok(snapshots) => snapshots,
        Err(error) => {
            found.denied = error.kind() == io::ErrorKind::PermissionDenied;
            return found;
        }
    };
    let mut kept = Vec::new();
    for snapshot in snapshots.flatten() {
        let name = snapshot.file_name();
        // Snapper puts the copy itself one folder deeper.
        let deeper = snapshot.path().join("snapshot");
        let root = if deeper.is_dir() {
            deeper
        } else {
            snapshot.path()
        };
        let version = root.join(inside);
        match fs::symlink_metadata(&version) {
            Ok(metadata) if is_same_kind(&metadata, current.as_ref()) => kept.push(Version {
                path: version,
                snapshot: name,
                modified: metadata.mtime(),
                size: metadata.len(),
                is_folder: metadata.is_dir(),
            }),
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => found.denied = true,
            _ => {}
        }
    }
    found.versions = distinct(kept, current.as_ref());
    found
}

fn is_same_kind(version: &Metadata, current: Option<&Metadata>) -> bool {
    let known = version.is_file() || version.is_dir();
    known && current.is_none_or(|current| current.is_dir() == version.is_dir())
}

/// A file that stayed the same is in every snapshot. A folder's date says little about
/// what is inside, so every snapshot of a folder stays.
fn distinct(mut versions: Vec<Version>, current: Option<&Metadata>) -> Vec<Version> {
    versions.sort_by(|left, right| {
        right
            .modified
            .cmp(&left.modified)
            .then_with(|| natural(&right.snapshot).cmp(&natural(&left.snapshot)))
    });
    versions.dedup_by(|later, kept| {
        !kept.is_folder && (kept.modified, kept.size) == (later.modified, later.size)
    });
    if let Some(current) = current {
        versions.retain(|version| {
            version.is_folder
                || (version.modified, version.size) != (current.mtime(), current.len())
        });
    }
    versions.truncate(MAX_VERSIONS);
    versions
}

/// Snapper numbers its snapshots, so 10 comes after 9.
fn natural(name: &OsString) -> (Option<u64>, &OsString) {
    (name.to_str().and_then(|name| name.parse().ok()), name)
}

#[cfg(test)]
mod tests;
