// SPDX-License-Identifier: MIT

//! Watches the folders of every folder rule while SFE runs, so files waiting to
//! be moved show up without opening the project. It only counts them.

use std::{
    cell::{Cell, RefCell},
    collections::{BTreeSet, HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
    time::Duration,
};

use gtk::{gio, glib, prelude::*};

use super::Watch;
use crate::{
    services::projects::Rule,
    ui::{browser::progress::notify, preferences::PreferenceManager},
};

/// Long enough for a download to reach its final name and for bursts to pass.
const SETTLE: Duration = Duration::from_secs(3);

type WaitingFiles = HashMap<String, HashSet<PathBuf>>;

#[derive(Default)]
struct Watcher {
    monitors: RefCell<HashMap<PathBuf, gio::FileMonitor>>,
    waiting: RefCell<WaitingFiles>,
    /// The first look at any rule only counts; what was there before is no news.
    looked: Cell<bool>,
    scheduled: Cell<bool>,
    checking: Cell<bool>,
    projects: RefCell<Option<Watch>>,
}

thread_local! {
    static WATCHER: Rc<Watcher> = Rc::default();
}

/// How many files wait to be moved by the rules of project `id`.
pub(crate) fn waiting_in(id: &str) -> usize {
    WATCHER.with(|watcher| watcher.waiting.borrow().get(id).map_or(0, HashSet::len))
}

/// The files [`waiting_in`] counts.
pub(super) fn files_waiting_in(id: &str) -> BTreeSet<PathBuf> {
    WATCHER.with(|watcher| {
        let waiting = watcher.waiting.borrow();
        waiting.get(id).into_iter().flatten().cloned().collect()
    })
}

/// Starts watching for the rest of the process. Later calls do nothing.
pub(crate) fn start() {
    WATCHER.with(|watcher| {
        if watcher.projects.borrow().is_some() {
            return;
        }
        let follow = watcher.clone();
        watcher
            .projects
            .replace(Some(super::connect_changed(move || follow.follow_rules())));
        watcher.follow_rules();
    });
}

/// Applies a change of the setting.
pub(crate) fn setting_changed() {
    WATCHER.with(|watcher| {
        if watcher.projects.borrow().is_some() {
            watcher.follow_rules();
        }
    });
}

fn watched_rules() -> Vec<(String, Rule)> {
    if !PreferenceManager::shared().watch_folder_rules() {
        return Vec::new();
    }
    let mounts = crate::adapters::mount_watch::latest();
    super::all()
        .iter()
        .flat_map(|project| {
            let id = project.id.clone();
            project
                .rules
                .iter()
                .map(move |rule| (id.clone(), rule.clone()))
        })
        .filter(|(_, rule)| {
            rule.source()
                .is_some_and(|source| !mounts.is_remote_share(&source))
        })
        .collect()
}

impl Watcher {
    fn follow_rules(self: &Rc<Self>) {
        let sources: HashSet<PathBuf> = watched_rules()
            .iter()
            .filter_map(|(_, rule)| rule.source())
            .collect();
        let known: HashSet<PathBuf> = self.monitors.borrow().keys().cloned().collect();
        if sources == known {
            if !sources.is_empty() {
                self.check_soon();
            }
            return;
        }
        self.monitors
            .borrow_mut()
            .retain(|folder, _| sources.contains(folder));
        for folder in sources.difference(&known) {
            self.watch(folder);
        }
        self.check();
    }

    fn watch(self: &Rc<Self>, folder: &PathBuf) {
        let monitor = gio::File::for_path(folder)
            .monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE);
        let monitor = match monitor {
            Ok(monitor) => monitor,
            Err(error) => {
                tracing::warn!(%error, "a rule's folder cannot be watched");
                return;
            }
        };
        let weak = Rc::downgrade(self);
        monitor.connect_changed(move |_, _, _, _| {
            if let Some(watcher) = weak.upgrade() {
                watcher.check_soon();
            }
        });
        self.monitors.borrow_mut().insert(folder.clone(), monitor);
    }

    fn check_soon(self: &Rc<Self>) {
        if self.scheduled.replace(true) {
            return;
        }
        let watcher = self.clone();
        glib::timeout_add_local_once(SETTLE, move || {
            watcher.scheduled.set(false);
            watcher.check();
        });
    }

    fn check(self: &Rc<Self>) {
        if self.checking.replace(true) {
            self.check_soon();
            return;
        }
        let rules = watched_rules();
        let news = self.looked.replace(!rules.is_empty());
        let watcher = self.clone();
        glib::spawn_future_local(async move {
            let found = gio::spawn_blocking(move || waiting_files(&rules)).await;
            watcher.checking.set(false);
            if let Ok(found) = found {
                watcher.show(found, news);
            }
        });
    }

    fn show(&self, found: WaitingFiles, news: bool) {
        let before = self.waiting.replace(found.clone());
        if before == found {
            return;
        }
        super::notify_changed();
        if !news {
            return;
        }
        for (id, files) in &found {
            let is_new = |file: &PathBuf| before.get(id).is_none_or(|known| !known.contains(file));
            if files.iter().any(is_new)
                && let Some(project) = super::find(id)
            {
                notify::files_waiting(id, &project.name, files.len());
            }
        }
    }
}

fn waiting_files(rules: &[(String, Rule)]) -> WaitingFiles {
    let mut waiting = WaitingFiles::new();
    for (id, rule) in rules {
        // A folder that is away, such as an unplugged drive, has nothing waiting.
        let files = rule.waiting().unwrap_or_default();
        if !files.is_empty() {
            waiting
                .entry(id.clone())
                .or_default()
                .extend(files.into_iter().map(|file| file.path));
        }
    }
    waiting
}

#[cfg(test)]
mod tests;
