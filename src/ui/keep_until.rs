// SPDX-License-Identifier: MIT

//! Keep for 7 days: files that go to the Trash by themselves when the time is up.

use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    time::Duration,
};

use gtk::{gio, glib};

use crate::{
    model::{FileEntry, Location},
    services::keep_until::KeepList,
    storage::writer::{self, Policy},
    ui::browser::BrowserView,
};

const FILE_NAME: &str = "keep-until.toml";
const KEPT_FOR: i64 = 7 * 24 * 60 * 60;
/// A start is busy enough already.
const FIRST_CHECK: Duration = Duration::from_secs(30);
const CHECKS: Duration = Duration::from_secs(10 * 60);

type View = Box<dyn Fn() -> Option<BrowserView>>;

#[derive(Default)]
struct Hub {
    list: RefCell<Option<KeepList>>,
    windows: RefCell<Vec<View>>,
    started: Cell<bool>,
}

thread_local! {
    static HUB: Hub = Hub::default();
}

fn path() -> PathBuf {
    crate::storage::config_directory().join(FILE_NAME)
}

fn read() -> KeepList {
    std::fs::read_to_string(path())
        .ok()
        .and_then(|contents| toml::from_str(&contents).ok())
        .unwrap_or_default()
}

fn now() -> i64 {
    glib::real_time() / 1_000_000
}

fn with_list<T>(run: impl FnOnce(&KeepList) -> T) -> T {
    HUB.with(|hub| run(hub.list.borrow_mut().get_or_insert_with(read)))
}

fn replace(list: KeepList) {
    match toml::to_string(&list) {
        Ok(contents) => drop(writer::save(
            path(),
            Some(contents.into_bytes()),
            Policy::State,
            Some("unable to save the files to keep for some days"),
        )),
        Err(error) => tracing::warn!(%error, "the files to keep for some days were not saved"),
    }
    HUB.with(|hub| hub.list.replace(Some(list)));
}

/// Whether the file is marked. `None` when it can't be.
pub(crate) fn is_marked(entry: &FileEntry) -> Option<bool> {
    markable(entry).map(|path| with_list(|list| list.has(path)))
}

fn markable(entry: &FileEntry) -> Option<&Path> {
    let path = entry.location.native_path()?;
    let fits = !entry.is_directory() && path.to_str().is_some();
    (fits && !crate::adapters::mount_watch::latest().is_remote_share(path)).then_some(path)
}

pub(crate) fn mark(entry: &FileEntry) -> bool {
    let Some(path) = markable(entry) else {
        return false;
    };
    let mut list = with_list(KeepList::clone);
    let marked = list.add(path, now() + KEPT_FOR);
    if marked {
        replace(list);
    }
    marked
}

pub(crate) fn unmark(entry: &FileEntry) {
    let mut list = with_list(KeepList::clone);
    if entry
        .location
        .native_path()
        .is_some_and(|path| list.remove(path))
    {
        replace(list);
    }
}

/// Lets due files be put in the Trash through `view`. The checks go on for the rest of
/// the process.
pub(crate) fn follow(view: impl Fn() -> Option<BrowserView> + 'static) {
    HUB.with(|hub| {
        hub.windows.borrow_mut().push(Box::new(view));
        if hub.started.replace(true) {
            return;
        }
        glib::timeout_add_local_once(FIRST_CHECK, || {
            check();
            glib::timeout_add_local(CHECKS, || {
                check();
                glib::ControlFlow::Continue
            });
        });
    });
}

fn free_view() -> Option<BrowserView> {
    HUB.with(|hub| {
        let mut windows = hub.windows.borrow_mut();
        windows.retain(|view| view().is_some());
        windows.iter().filter_map(|view| view()).find(|view| {
            let browser = view.browser();
            browser.can_start_operation() && !browser.is_operating()
        })
    })
}

fn check() {
    if !with_list(|list| list.is_due(now())) {
        return;
    }
    let Some(view) = free_view() else {
        return;
    };
    let before = with_list(KeepList::clone);
    glib::spawn_future_local(async move {
        let mut list = before.clone();
        let taken = gio::spawn_blocking(move || {
            let due = list.take_due(now());
            (due, list)
        });
        let Ok((due, list)) = taken.await else {
            return;
        };
        // Another file was marked meanwhile; the next check starts from the new list.
        if with_list(|current| *current != before) {
            return;
        }
        if list != before {
            replace(list);
        }
        let mut entries = Vec::new();
        for path in due {
            if let Ok(entry) = crate::adapters::query_file_entry(Location::local(path)).await {
                entries.push(entry);
            }
        }
        view.trash_kept(entries);
    });
}
