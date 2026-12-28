// SPDX-License-Identifier: MIT

//! The dot on files that came since the user last looked into their folder.

use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::OsStr,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use gtk::glib;

use crate::{
    services::visits::{Known, Visits},
    storage::writer::{self, Policy},
    ui::preferences::{NewFileDots, PreferenceManager},
};

const FILE_NAME: &str = "visits.toml";
/// Coming back this soon is still the same visit, so the dots stay.
const SAME_VISIT: Duration = Duration::from_secs(10 * 60);

#[derive(Default)]
struct Hub {
    visits: Option<Visits>,
    /// What each open folder held at the last visit.
    open: HashMap<PathBuf, (Instant, Option<Known>)>,
}

thread_local! {
    static HUB: RefCell<Hub> = RefCell::default();
}

fn path() -> PathBuf {
    crate::storage::config_directory().join(FILE_NAME)
}

fn read() -> Visits {
    std::fs::read_to_string(path())
        .ok()
        .and_then(|contents| toml::from_str(&contents).ok())
        .unwrap_or_default()
}

fn applies_to(folder: &Path) -> bool {
    match PreferenceManager::shared().new_file_dots() {
        NewFileDots::Off => false,
        NewFileDots::Everywhere => true,
        NewFileDots::Downloads => {
            glib::user_special_dir(glib::UserDirectory::Downloads).as_deref() == Some(folder)
        }
    }
}

/// Call before the rows of `folder` are shown.
pub(crate) fn enter(folder: &Path) {
    if !applies_to(folder) {
        return;
    }
    HUB.with_borrow_mut(|hub| {
        let same_visit = hub
            .open
            .get(folder)
            .is_some_and(|(since, _)| since.elapsed() < SAME_VISIT);
        if !same_visit {
            let known = hub.visits.get_or_insert_with(read).known(folder);
            hub.open
                .insert(folder.to_path_buf(), (Instant::now(), known));
        }
    });
}

/// Remembers `names` as seen, for the next visit.
pub(crate) fn seen<'a>(folder: &Path, names: impl ExactSizeIterator<Item = &'a OsStr>) {
    if !applies_to(folder) {
        return;
    }
    let contents = HUB.with_borrow_mut(|hub| {
        let visits = hub.visits.get_or_insert_with(read);
        visits
            .record(folder, names)
            .then(|| toml::to_string(visits))
    });
    match contents {
        Some(Ok(contents)) => drop(writer::save(
            path(),
            Some(contents.into_bytes()),
            Policy::State,
            Some("unable to save visited folders"),
        )),
        Some(Err(error)) => tracing::warn!(%error, "visited folders could not be saved"),
        None => {}
    }
}

pub(crate) fn is_new(path: &Path) -> bool {
    let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
        return false;
    };
    HUB.with_borrow(|hub| {
        let known = hub.open.get(folder).and_then(|(_, known)| known.as_ref());
        known.is_some_and(|known| !known.has(name))
    }) && applies_to(folder)
}

pub(crate) fn forget() {
    HUB.with_borrow_mut(|hub| {
        *hub = Hub {
            visits: Some(Visits::default()),
            open: HashMap::new(),
        };
    });
    drop(writer::save(
        path(),
        None,
        Policy::State,
        Some("unable to remove visited folders"),
    ));
}

#[cfg(test)]
mod tests;
