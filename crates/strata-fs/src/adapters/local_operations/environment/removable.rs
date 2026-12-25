// SPDX-License-Identifier: MIT

use std::{
    collections::HashSet,
    ffi::OsStr,
    os::fd::BorrowedFd,
    path::{Path, PathBuf},
};

const MEMORY_CARD: &str = "SD";

/// The kernel's `removable` flag marks a card reader's or pendrive's medium, but neither a
/// USB disk nor a built-in reader's card.
pub(super) fn device_is_removable(fd: BorrowedFd<'_>) -> bool {
    let Ok(stat) = rustix::fs::fstat(fd) else {
        return false;
    };
    let device = PathBuf::from("/sys/dev/block").join(format!(
        "{}:{}",
        rustix::fs::major(stat.st_dev),
        rustix::fs::minor(stat.st_dev)
    ));
    node_is_removable(&device, &mut HashSet::new())
}

/// An encrypted or mapped device is as removable as those beneath it.
fn node_is_removable(node: &Path, visited: &mut HashSet<PathBuf>) -> bool {
    let Ok(node) = std::fs::canonicalize(node) else {
        return false;
    };
    if !visited.insert(node.clone()) {
        return false;
    }
    on_usb(&node)
        || [Some(node.as_path()), node.parent()]
            .into_iter()
            .flatten()
            .any(is_removable_disk)
        || std::fs::read_dir(node.join("slaves")).is_ok_and(|slaves| {
            slaves
                .flatten()
                .any(|slave| node_is_removable(&slave.path(), visited))
        })
}

fn on_usb(node: &Path) -> bool {
    node.iter().filter_map(OsStr::to_str).any(|part| {
        part.strip_prefix("usb")
            .is_some_and(|bus| !bus.is_empty() && bus.bytes().all(|byte| byte.is_ascii_digit()))
    })
}

fn is_removable_disk(disk: &Path) -> bool {
    let holds = |name: &str, value: &str| {
        std::fs::read_to_string(disk.join(name)).is_ok_and(|held| held.trim() == value)
    };
    holds("removable", "1") || holds("device/type", MEMORY_CARD)
}

#[cfg(test)]
mod tests;
