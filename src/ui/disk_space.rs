// SPDX-License-Identifier: MIT

//! How much room a filesystem has, for the drive dialogs and the status bar.

use std::path::Path;

use gtk::glib;

/// Network folders mounted by GVfs can block a space query for a long time.
pub(in crate::ui) fn is_network_mount(path: &Path) -> bool {
    let gvfs = glib::user_runtime_dir().join("gvfs");
    path.starts_with(&gvfs) || path.starts_with(glib::home_dir().join(".gvfs"))
}

/// A drive this full is shown as nearly full.
pub(in crate::ui) const NEARLY_FULL: f64 = 0.9;

/// Total and available bytes for a mounted path, or `None` when the
/// filesystem does not report capacity.
pub(in crate::ui) fn usage_for_path(path: &Path) -> Option<(u64, u64)> {
    let stat = rustix::fs::statvfs(path).ok()?;
    if stat.f_blocks == 0 {
        return None;
    }
    let block = if stat.f_frsize > 0 {
        stat.f_frsize
    } else {
        stat.f_bsize.max(1)
    };
    Some((
        stat.f_blocks.saturating_mul(block),
        stat.f_bavail.saturating_mul(block),
    ))
}

#[cfg(test)]
mod tests;
