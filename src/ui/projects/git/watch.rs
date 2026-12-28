// SPDX-License-Identifier: MIT

//! Notices what others do in the repository while its page is open.

use std::{cell::RefCell, path::Path, rc::Weak, time::Duration};

use gtk::{gio, glib, prelude::*};

use super::Git;
use crate::services::git;

/// One Git command writes several files.
const SETTLE: Duration = Duration::from_millis(400);

#[derive(Default)]
pub(super) struct Watch {
    monitor: RefCell<Option<gio::FileMonitor>>,
    waiting: RefCell<Option<glib::SourceId>>,
}

impl Watch {
    /// Commits, ticks and switched branches all change a file right in Git's folder.
    pub(super) fn start(&self, git: &Weak<Git>, top: &Path) {
        let folder = git::git_folder(top);
        let monitor = folder.and_then(|folder| {
            let folder = gio::File::for_path(folder);
            folder
                .monitor_directory(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
                .ok()
        });
        if let Some(monitor) = &monitor {
            let git = git.clone();
            monitor.connect_changed(move |_, _, _, _| {
                if let Some(git) = git.upgrade() {
                    git.watch.read_soon(&git);
                }
            });
        }
        self.monitor.replace(monitor);
    }

    pub(super) fn stop(&self) {
        self.monitor.take();
        if let Some(waiting) = self.waiting.take() {
            waiting.remove();
        }
    }

    fn read_soon(&self, git: &Git) {
        if self.waiting.borrow().is_some() {
            return;
        }
        let weak = git.weak.clone();
        let waiting = glib::timeout_add_local_once(SETTLE, move || {
            if let Some(git) = weak.upgrade() {
                git.watch.waiting.take();
                git.read();
            }
        });
        self.waiting.replace(Some(waiting));
    }
}

/// An edited file is no change in Git's folder, so the page also looks when the
/// pointer comes back to it, such as from an editor beside it.
pub(super) fn read_on_enter(git: &Weak<Git>, widget: &gtk::Box) {
    let pointer = gtk::EventControllerMotion::new();
    let git = git.clone();
    pointer.connect_enter(move |_, _, _| {
        if let Some(git) = git.upgrade() {
            git.watch.read_soon(&git);
        }
    });
    widget.add_controller(pointer);
}
