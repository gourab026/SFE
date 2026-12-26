// SPDX-License-Identifier: MIT

//! What every window knows of how much of each project changed lately.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::PathBuf,
    rc::Rc,
    time::{Duration, Instant},
};

use gtk::glib;

use super::{Changed, Watch};
use crate::services::{
    Listeners,
    projects::{self as service, Activity, Summary},
};

/// Measuring reads every folder, so it is repeated only after this long.
const FRESH: Duration = Duration::from_secs(5 * 60);

struct Measured {
    roots: Vec<PathBuf>,
    at: Instant,
}

#[derive(Default)]
struct Hub {
    known: RefCell<HashMap<String, Activity>>,
    /// The projects measured since SFE started.
    measured: RefCell<HashMap<String, Measured>>,
    requested: Cell<bool>,
    listeners: Rc<Listeners<Changed>>,
}

thread_local! {
    static HUB: Hub = Hub::default();
}

pub(super) fn of(id: &str) -> Activity {
    HUB.with(|hub| hub.known.borrow().get(id).cloned())
        .unwrap_or_default()
}

/// Calls `listener` after every change until the returned guard is dropped.
pub(super) fn connect_changed(listener: impl Fn() + 'static) -> Watch {
    HUB.with(|hub| hub.listeners.add(Rc::new(listener)))
}

fn notify_changed() {
    let listeners = HUB.with(|hub| hub.listeners.clone());
    listeners.notify(|listener| listener());
}

/// Reads what earlier runs kept, the first time any page asks for it.
pub(super) fn load() {
    if HUB.with(|hub| hub.requested.replace(true)) {
        return;
    }
    glib::spawn_future_local(async {
        match service::load_activity().await {
            Ok(saved) => {
                HUB.with(|hub| {
                    let mut known = hub.known.borrow_mut();
                    for (id, activity) in saved {
                        known.entry(id).or_insert(activity);
                    }
                });
                notify_changed();
            }
            Err(error) => tracing::warn!(%error, "unable to read project activity"),
        }
    });
}

/// Whether these folders of the project `id` were measured moments ago.
pub(super) fn is_fresh(id: &str, roots: &[PathBuf]) -> bool {
    HUB.with(|hub| {
        let measured = hub.measured.borrow();
        let measured = measured.get(id);
        measured.is_some_and(|measured| measured.roots == roots && measured.at.elapsed() < FRESH)
    })
}

/// Keeps what was just found in the folders of a project.
pub(super) fn note(id: &str, roots: Vec<PathBuf>, found: Summary) {
    if super::find(id).is_none() {
        return;
    }
    let id = id.to_owned();
    let at = Instant::now();
    HUB.with(|hub| {
        let mut measured = hub.measured.borrow_mut();
        measured.insert(id.clone(), Measured { roots, at });
    });
    glib::spawn_future_local(async move {
        match service::note_activity(id.clone(), found).await {
            Ok(activity) => {
                HUB.with(|hub| hub.known.borrow_mut().insert(id, activity));
                notify_changed();
            }
            Err(error) => tracing::warn!(%error, "unable to save project activity"),
        }
    });
}

/// Drops what is known of a deleted project.
pub(super) fn forget(id: &str) {
    HUB.with(|hub| {
        hub.known.borrow_mut().remove(id);
        hub.measured.borrow_mut().remove(id);
    });
    let forgetting = service::forget_activity(id.to_owned());
    glib::spawn_future_local(async move {
        if let Err(error) = forgetting.await {
            tracing::warn!(%error, "unable to forget project activity");
        }
    });
}
