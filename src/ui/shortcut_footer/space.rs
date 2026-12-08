// SPDX-License-Identifier: MIT

//! The free space on the current folder's drive, at the end of the status bar.
//! It is read off the main thread, when the folder changes and at most every
//! few seconds after that, and only for local folders.

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
};

use gtk::{gio, glib, prelude::*};

use super::ShortcutFooter;

/// Re-read the same drive at most this often, so copies show up soon after.
const REFRESH_MICROS: i64 = 10_000_000;

#[derive(Default)]
pub(super) struct SpaceQuery {
    path: Option<PathBuf>,
    at: i64,
    running: bool,
}

impl SpaceQuery {
    /// Whether to read `path` at `now`. Another folder always gets its own
    /// read; the older answer is then dropped as stale.
    pub(super) fn due(&self, path: &Path, now: i64) -> bool {
        if self.path.as_deref() != Some(path) {
            return true;
        }
        !self.running && now - self.at >= REFRESH_MICROS
    }
}

/// Network folders mounted by GVfs can block a space query for a long time.
pub(super) fn is_network_mount(path: &Path) -> bool {
    let gvfs = glib::user_runtime_dir().join("gvfs");
    path.starts_with(&gvfs) || path.starts_with(glib::home_dir().join(".gvfs"))
}

pub(super) type SharedSpace = Rc<RefCell<SpaceQuery>>;

pub(super) fn free_space_text(available: u64) -> String {
    rust_i18n::t!("%{size} free", size = crate::i18n::file_size(available)).into_owned()
}

impl ShortcutFooter {
    pub(super) fn refresh_space(&self, browser: &crate::app::Browser) {
        let path = browser
            .active_location()
            .and_then(|location| location.native_path().map(Path::to_owned));
        let Some(path) = path.filter(|path| !is_network_mount(path)) else {
            self.space.set_visible(false);
            return;
        };
        let now = glib::monotonic_time();
        {
            let mut query = self.space_query.borrow_mut();
            if !query.due(&path, now) {
                return;
            }
            *query = SpaceQuery {
                path: Some(path.clone()),
                at: now,
                running: true,
            };
        }
        let footer = self.clone();
        glib::spawn_future_local(async move {
            let asked = path.clone();
            let usage = gio::spawn_blocking(move || crate::ui::disk_space::usage_for_path(&asked))
                .await
                .ok()
                .flatten();
            footer.show_space(&path, usage.map(|(_, available)| available));
        });
    }

    fn show_space(&self, path: &Path, available: Option<u64>) {
        {
            let mut query = self.space_query.borrow_mut();
            // A newer folder's answer is on its way; this one is stale.
            if query.path.as_deref() != Some(path) {
                return;
            }
            query.running = false;
        }
        match available {
            Some(bytes) => {
                self.space.set_label(&free_space_text(bytes));
                self.space.set_visible(true);
            }
            None => self.space.set_visible(false),
        }
    }
}

#[cfg(test)]
mod tests;
