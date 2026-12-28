// SPDX-License-Identifier: MIT

//! How much room a filesystem has, for the drive dialogs and the status bar.

use std::path::Path;

use gtk::{glib, prelude::*};
use rustix::fs::{StatVfs, StatVfsMountFlags};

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
    usage(&rustix::fs::statvfs(measured(path)).ok()?)
}

/// Where to look at the drive that `path` is on.
pub(in crate::ui) fn measured(path: &Path) -> &Path {
    if path == Path::new("/") {
        crate::host::system_drive()
    } else {
        path
    }
}

fn usage(stat: &StatVfs) -> Option<(u64, u64)> {
    // A disc never has free space, which does not make it nearly full.
    let is_disc = stat.f_bavail == 0 && stat.f_flag.contains(StatVfsMountFlags::RDONLY);
    if stat.f_blocks == 0 || is_disc {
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

/// A thin bar for a share from 0 to 1, in the accent color at every level.
pub(in crate::ui) fn usage_bar() -> gtk::LevelBar {
    let bar = gtk::LevelBar::builder()
        .min_value(0.0)
        .max_value(1.0)
        .mode(gtk::LevelBarMode::Continuous)
        .build();
    // The theme's own fill levels would recolour it.
    for name in [
        gtk::LEVEL_BAR_OFFSET_LOW,
        gtk::LEVEL_BAR_OFFSET_HIGH,
        gtk::LEVEL_BAR_OFFSET_FULL,
    ] {
        bar.remove_offset_value(Some(name));
    }
    bar.add_css_class("sidebar-usage");
    bar
}

#[cfg(test)]
mod tests;
