// SPDX-License-Identifier: MIT

use std::{
    collections::HashSet,
    ffi::OsStr,
    os::fd::BorrowedFd,
    path::{Path, PathBuf},
};

const DEVICES: &str = "/sys/dev/block";
const MEMORY_CARD: &str = "SD";

/// The kernel's `removable` flag marks a card reader's or pendrive's medium, but neither a
/// USB disk nor a built-in reader's card.
pub(super) fn device_is_removable(fd: BorrowedFd<'_>) -> bool {
    let Ok(stat) = rustix::fs::fstat(fd) else {
        return false;
    };
    let node = device_node(Path::new(DEVICES), stat.st_dev);
    node_is_removable(&node, &mut HashSet::new())
}

fn device_node(devices: &Path, device: u64) -> PathBuf {
    let (major, minor) = (rustix::fs::major(device), rustix::fs::minor(device));
    devices.join(format!("{major}:{minor}"))
}

/// The kernel forgets a drive as soon as it is pulled out, while its folders can stay open.
/// Filesystems without a device of their own, such as Btrfs, never tell.
pub(super) fn device_is_gone(fd: BorrowedFd<'_>) -> bool {
    rustix::fs::fstat(fd).is_ok_and(|stat| is_forgotten(Path::new(DEVICES), stat.st_dev))
}

fn is_forgotten(devices: &Path, device: u64) -> bool {
    rustix::fs::major(device) != 0
        && devices.is_dir()
        && matches!(device_node(devices, device).try_exists(), Ok(false))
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
