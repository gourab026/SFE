// SPDX-License-Identifier: MIT

//! Searches kept for later, offered while the search field is empty. Dates stay
//! relative: "last 7 days" always counts from the day the search runs.

use std::{cell::RefCell, path::PathBuf};

use serde::{Deserialize, Serialize};

use super::filter_bar::describe;
use crate::{
    services::SearchFilters,
    storage::writer::{self, Policy},
};

const FILE_NAME: &str = "searches.toml";
const MAX_SAVED: usize = 20;

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub(super) struct SavedSearch {
    pub(super) text: String,
    pub(super) filters: SearchFilters,
}

#[derive(Debug, Default, Deserialize, Serialize)]
#[serde(default)]
struct Stored {
    searches: Vec<SavedSearch>,
}

thread_local! {
    static SAVED: RefCell<Option<Vec<SavedSearch>>> = const { RefCell::new(None) };
}

impl SavedSearch {
    pub(super) fn label(&self) -> String {
        let filters = describe(&self.filters);
        match (self.text.is_empty(), filters.is_empty()) {
            (true, _) => filters,
            (false, true) => self.text.clone(),
            (false, false) => format!("{} · {filters}", self.text),
        }
    }
}

fn path() -> PathBuf {
    crate::storage::config_directory().join(FILE_NAME)
}

/// Newest first.
pub(super) fn all() -> Vec<SavedSearch> {
    SAVED.with_borrow_mut(|saved| saved.get_or_insert_with(read).clone())
}

fn read() -> Vec<SavedSearch> {
    std::fs::read_to_string(path())
        .ok()
        .and_then(|contents| match toml::from_str::<Stored>(&contents) {
            Ok(stored) => Some(stored.searches),
            Err(error) => {
                tracing::warn!(%error, "saved searches could not be read");
                None
            }
        })
        .unwrap_or_default()
}

pub(super) fn add(search: SavedSearch) {
    let mut searches = all();
    searches.retain(|known| *known != search);
    searches.insert(0, search);
    searches.truncate(MAX_SAVED);
    write(searches);
}

pub(super) fn remove(search: &SavedSearch) {
    let mut searches = all();
    searches.retain(|known| known != search);
    write(searches);
}

fn write(searches: Vec<SavedSearch>) {
    let stored = Stored { searches };
    match toml::to_string(&stored) {
        Ok(contents) => drop(writer::save(
            path(),
            Some(contents.into_bytes()),
            Policy::State,
            Some("unable to save searches"),
        )),
        Err(error) => tracing::warn!(%error, "unable to save searches"),
    }
    SAVED.replace(Some(stored.searches));
}

#[cfg(test)]
pub(super) fn forget_for_test() {
    writer::settle();
    SAVED.replace(None);
}
