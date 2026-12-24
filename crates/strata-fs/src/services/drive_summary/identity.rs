// SPDX-License-Identifier: MIT

use std::{fs, path::Path};

use crate::adapters::MountTable;

/// Tells the drive at `path` from others that use the same folder at another time.
/// Asks the disk, so it belongs off the interface thread.
pub fn drive_key(path: &Path) -> String {
    key_in(&MountTable::current(), path, Path::new("/dev/disk/by-uuid"))
}

pub(super) fn key_in(mounts: &MountTable, path: &Path, identifiers: &Path) -> String {
    let Some((_, site)) = mounts.mount_at(path) else {
        return format!("path:{}", path.display());
    };
    mounts
        .source_for(path)
        .and_then(|device| identifier(device, identifiers))
        // Parts of one Btrfs drive are mounted in several places.
        .map_or_else(
            || format!("path:{}", site.point.display()),
            |id| format!("{id}:{}", site.root.display()),
        )
}

fn identifier(device: &Path, identifiers: &Path) -> Option<String> {
    let device = device.canonicalize().ok()?;
    fs::read_dir(identifiers)
        .ok()?
        .filter_map(Result::ok)
        .find(|link| link.path().canonicalize().is_ok_and(|at| at == device))
        .map(|link| link.file_name().to_string_lossy().into_owned())
}
