// SPDX-License-Identifier: MIT

//! The drives the system runs from. GIO hides them from the device list, but
//! they are the ones that fill up: the root filesystem, and the home folder's
//! own filesystem when it is a separate partition.

use std::{
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

use crate::{assets::icons, i18n::tr, ui::disk_space::measured};

#[derive(PartialEq)]
pub(super) struct SystemDrive {
    pub(super) icon: &'static str,
    pub(super) name: String,
    /// Where the drive is mounted, which a click opens.
    pub(super) root: PathBuf,
}

/// "This computer" for `/`, then "Home drive" when home is on another filesystem.
pub(super) fn system_drives(home: &Path) -> Vec<SystemDrive> {
    let mut drives = vec![SystemDrive {
        icon: icons::MONITOR,
        name: tr("This computer"),
        root: PathBuf::from("/"),
    }];
    if let Some(root) = separate_mount_root(home, device_of) {
        drives.push(SystemDrive {
            icon: icons::HARD_DRIVE,
            name: tr("Home drive"),
            root,
        });
    }
    drives
}

fn device_of(path: &Path) -> Option<u64> {
    let metadata = std::fs::metadata(measured(path)).ok()?;
    Some(metadata.dev())
}

/// The mount point of the filesystem holding `path`, when that is not the
/// root filesystem.
fn separate_mount_root(path: &Path, device: impl Fn(&Path) -> Option<u64>) -> Option<PathBuf> {
    let own = device(path)?;
    if device(Path::new("/"))? == own {
        return None;
    }
    let mut root = path;
    while let Some(parent) = root.parent() {
        if device(parent) != Some(own) {
            break;
        }
        root = parent;
    }
    Some(root.to_path_buf())
}

#[cfg(test)]
mod tests;
