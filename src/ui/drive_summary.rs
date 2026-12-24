// SPDX-License-Identifier: MIT

//! What the Overview knows about the drives, shared by every window. A count belongs to
//! the application, so it goes on while its page is rebuilt or closed.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use gtk::{gio, glib};

use super::{disk_space, latest::Latest};
use crate::services::{
    ListenerGuard, Listeners,
    disk_usage::Progress,
    drive_summary::{self as service, CleanUp, Count, Drive, Request, Saved},
};

const PROGRESS_INTERVAL: Duration = Duration::from_millis(400);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::ui) enum Change {
    /// A running count got further.
    Progress,
    /// Something went into the Trash or out of it.
    Trash,
    State,
}

type Changed = Rc<dyn Fn(Change)>;
pub(in crate::ui) type Watch = ListenerGuard<Changed>;

/// A mounted drive as the system reports it now.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::ui) struct Mounted {
    pub(in crate::ui) key: String,
    pub(in crate::ui) total: u64,
    pub(in crate::ui) free: u64,
}

impl Mounted {
    pub(in crate::ui) fn used_share(&self) -> f64 {
        let used = self.total.saturating_sub(self.free);
        (used as f64 / self.total.max(1) as f64).clamp(0.0, 1.0)
    }

    pub(in crate::ui) fn is_nearly_full(&self) -> bool {
        self.used_share() >= disk_space::NEARLY_FULL
    }
}

struct Running {
    root: PathBuf,
    files: Arc<AtomicU64>,
}

#[derive(Default)]
struct Hub {
    saved: RefCell<Rc<Saved>>,
    is_loaded: Cell<bool>,
    /// Counts that could not be saved, for as long as SFE runs.
    unsaved: RefCell<HashMap<String, Count>>,
    mounted: RefCell<HashMap<PathBuf, Mounted>>,
    running: RefCell<Option<Running>>,
    failed: RefCell<Option<PathBuf>>,
    work: Latest,
    chosen: RefCell<Option<PathBuf>>,
    shows_kinds: Cell<bool>,
    listeners: Rc<Listeners<Changed>>,
}

thread_local! {
    static HUB: Hub = Hub::default();
}

fn hub<T>(read: impl FnOnce(&Hub) -> T) -> T {
    HUB.with(read)
}

/// Calls `listener` after every change until the returned guard is dropped.
pub(in crate::ui) fn connect_changed(listener: impl Fn(Change) + 'static) -> Watch {
    hub(|hub| hub.listeners.add(Rc::new(listener)))
}

fn notify(change: Change) {
    let listeners = hub(|hub| hub.listeners.clone());
    listeners.notify(|listener| listener(change));
}

pub(in crate::ui) fn note_trash_change() {
    notify(Change::Trash);
}

fn adopt(saved: Saved) {
    let changed = hub(|hub| {
        let is_first = !hub.is_loaded.replace(true);
        let changed = is_first || **hub.saved.borrow() != saved;
        if changed {
            hub.saved.replace(Rc::new(saved));
        }
        changed
    });
    if changed {
        notify(Change::State);
    }
}

/// Reads what is saved, which other windows and runs may have changed.
pub(in crate::ui) fn load() {
    glib::spawn_future_local(async {
        match service::load().await {
            Ok(saved) => adopt(saved),
            Err(error) => {
                tracing::warn!(%error, "unable to read the drive summary");
                hub(|hub| hub.is_loaded.set(true));
                notify(Change::State);
            }
        }
    });
}

/// Whether what was saved is known, so that nothing found means nothing was saved.
pub(in crate::ui) fn is_loaded() -> bool {
    hub(|hub| hub.is_loaded.get())
}

/// Whether the change was saved.
async fn change(apply: impl FnOnce(&mut Saved) + Send + 'static) -> bool {
    match service::change(apply).await {
        Ok(saved) => {
            adopt(saved);
            true
        }
        Err(error) => {
            tracing::warn!(%error, "unable to save the drive summary");
            false
        }
    }
}

/// A full drive may have no room for the result, which is still worth showing.
async fn keep_count(key: String, count: Count) {
    let (drive, added) = (key.clone(), count.clone());
    let is_saved =
        change(move |saved| saved.drives.entry(drive).or_default().add_count(added)).await;
    hub(|hub| {
        let mut unsaved = hub.unsaved.borrow_mut();
        if is_saved {
            unsaved.remove(&key);
        } else {
            unsaved.insert(key, count);
        }
    });
}

pub(in crate::ui) fn mounted(root: &Path) -> Option<Mounted> {
    hub(|hub| hub.mounted.borrow().get(root).cloned())
}

/// Asks the system about the drive at `root`; listeners hear when the answer is new.
pub(in crate::ui) fn look_up(root: PathBuf) {
    glib::spawn_future_local(async move {
        let asked = root.clone();
        let found = gio::spawn_blocking(move || {
            let usage = disk_space::usage_for_path(&asked)?;
            service::note_free(&asked, usage);
            Some(Mounted {
                key: service::drive_key(&asked),
                total: usage.0,
                free: usage.1,
            })
        })
        .await
        .ok()
        .flatten();
        let Some(found) = found else {
            return;
        };
        let before = hub(|hub| hub.mounted.borrow_mut().insert(root, found.clone()));
        if before.as_ref() != Some(&found) {
            notify(Change::State);
        }
    });
}

/// What is saved about the drive at `root`.
pub(in crate::ui) fn drive(root: &Path) -> Option<Drive> {
    let key = mounted(root)?.key;
    hub(|hub| {
        let saved = hub.saved.borrow().drives.get(&key).cloned();
        let Some(count) = hub.unsaved.borrow().get(&key).cloned() else {
            return saved;
        };
        let mut drive = saved.unwrap_or_default();
        drive.add_count(count);
        Some(drive)
    })
}

pub(in crate::ui) fn clean_up() -> Option<CleanUp> {
    hub(|hub| hub.saved.borrow().clean_up)
}

/// Remembers how much a look for unused files found.
pub(in crate::ui) fn note_clean_up(bytes: u64) {
    let Ok(now) = glib::DateTime::now_local() else {
        return;
    };
    let at = now.to_unix();
    glib::spawn_future_local(async move {
        change(move |saved| saved.clean_up = Some(CleanUp { at, bytes })).await;
    });
}

/// `bytes` of the unused files found went to the Trash.
pub(in crate::ui) fn note_cleaned(bytes: u64) {
    glib::spawn_future_local(async move {
        change(move |saved| {
            if let Some(clean_up) = &mut saved.clean_up {
                clean_up.bytes = clean_up.bytes.saturating_sub(bytes);
            }
        })
        .await;
    });
}

pub(in crate::ui) fn chosen() -> Option<PathBuf> {
    hub(|hub| hub.chosen.borrow().clone())
}

pub(in crate::ui) fn choose(root: PathBuf) {
    if hub(|hub| hub.chosen.replace(Some(root.clone()))) != Some(root) {
        notify(Change::State);
    }
}

pub(in crate::ui) fn shows_kinds() -> bool {
    hub(|hub| hub.shows_kinds.get())
}

pub(in crate::ui) fn show_kinds(kinds: bool) {
    if hub(|hub| hub.shows_kinds.replace(kinds)) != kinds {
        notify(Change::State);
    }
}

/// The drive being counted.
pub(in crate::ui) fn counting() -> Option<PathBuf> {
    hub(|hub| {
        let running = hub.running.borrow();
        running.as_ref().map(|running| running.root.clone())
    })
}

pub(in crate::ui) fn files_so_far() -> u64 {
    hub(|hub| {
        let running = hub.running.borrow();
        running
            .as_ref()
            .map_or(0, |running| running.files.load(Ordering::Relaxed))
    })
}

pub(in crate::ui) fn has_failed(root: &Path) -> bool {
    hub(|hub| hub.failed.borrow().as_deref() == Some(root))
}

/// Counts the drive at `root`, unless a count is running already.
pub(in crate::ui) fn count(root: PathBuf) {
    if counting().is_some() {
        return;
    }
    let files = Arc::new(AtomicU64::new(0));
    let cancel = hub(|hub| {
        hub.failed.take();
        hub.running.replace(Some(Running {
            root: root.clone(),
            files: files.clone(),
        }));
        hub.work.start()
    });
    notify(Change::State);
    report_progress(cancel.clone());
    glib::spawn_future_local(async move {
        let (asked, stopped, counted) = (root.clone(), cancel.clone(), files.clone());
        let found = gio::spawn_blocking(move || read_drive(&asked, &cancel, &counted)).await;
        if stopped.swap(true, Ordering::Relaxed) {
            return;
        }
        match found {
            Ok(Some((key, count))) => keep_count(key, count).await,
            _ => {
                hub(|hub| hub.failed.replace(Some(root)));
            }
        }
        // Stopped while it was saved, another count may be running by now.
        hub(|hub| {
            let mut running = hub.running.borrow_mut();
            running.take_if(|running| Arc::ptr_eq(&running.files, &files));
        });
        notify(Change::State);
    });
}

fn read_drive(root: &Path, cancel: &AtomicBool, files: &AtomicU64) -> Option<(String, Count)> {
    let request = Request {
        root,
        home: &glib::home_dir(),
        now: &glib::DateTime::now_local().ok()?,
    };
    let count = service::count(&request, cancel, &mut |progress: Progress| {
        files.store(progress.files as u64, Ordering::Relaxed);
    });
    match count {
        Ok(count) => Some((service::drive_key(root), count?)),
        Err(error) => {
            tracing::warn!(%error, "unable to count a drive");
            None
        }
    }
}

fn report_progress(ended: Arc<AtomicBool>) {
    glib::timeout_add_local(PROGRESS_INTERVAL, move || {
        if ended.load(Ordering::Relaxed) {
            return glib::ControlFlow::Break;
        }
        notify(Change::Progress);
        glib::ControlFlow::Continue
    });
}

pub(in crate::ui) fn stop() {
    let was_running = hub(|hub| {
        hub.work.cancel();
        hub.running.take().is_some()
    });
    if was_running {
        notify(Change::State);
    }
}

/// Lets go of the drive mounted at `mount`, which is about to be released.
pub(in crate::ui) fn release(mount: &Path) {
    if counting().is_some_and(|root| root.starts_with(mount)) {
        stop();
    }
}

#[cfg(test)]
mod tests;
