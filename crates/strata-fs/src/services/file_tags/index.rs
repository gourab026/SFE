// SPDX-License-Identifier: MIT

//! SFE's list of coloured items, so a colour's view opens without searching
//! every drive. An item joins when SFE reads or sets its colours, and leaves
//! only once it is confirmed gone or confirmed to have lost the colour; an
//! unplugged or silent drive keeps its items listed for when it returns.
//!
//! The list lives in memory until [`use_file`] names where it is kept, which
//! the app does at startup, so tests never touch a real profile.

use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::{Path, PathBuf},
    sync::Mutex,
};

use super::colours::{ColourSet, TagColour};

/// Items kept per colour; past it, new items still show dots but are not listed.
pub const PER_COLOUR_LIMIT: usize = 5000;
/// A larger file is ignored rather than parsed.
const FILE_LIMIT: u64 = 8 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TagIndex {
    colours: BTreeMap<TagColour, BTreeSet<PathBuf>>,
}

impl TagIndex {
    /// Notes that `path` carries exactly `colours`; returns whether anything changed.
    pub fn record(&mut self, path: &Path, colours: ColourSet) -> bool {
        if !path.is_absolute() || path.to_str().is_none() {
            return false;
        }
        let mut changed = false;
        for colour in TagColour::ALL {
            let listed = self.colours.entry(colour).or_default();
            if colours.contains(colour) {
                if listed.len() < PER_COLOUR_LIMIT && !listed.contains(path) {
                    changed |= listed.insert(path.to_path_buf());
                }
            } else {
                changed |= listed.remove(path);
            }
        }
        self.colours.retain(|_, listed| !listed.is_empty());
        changed
    }

    /// The listed items of one colour, in path order.
    pub fn paths(&self, colour: TagColour) -> Vec<PathBuf> {
        self.colours
            .get(&colour)
            .map(|listed| listed.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Colours with at least one listed item.
    pub fn in_use(&self) -> ColourSet {
        let mut set = ColourSet::default();
        for colour in self.colours.keys() {
            set.insert(*colour);
        }
        set
    }

    /// `{"red": ["/path", …], …}`; unknown colours, relative paths and
    /// anything past the limit are dropped, and a damaged file reads as empty.
    pub fn from_json(bytes: &[u8]) -> Self {
        let parsed: BTreeMap<String, Vec<String>> =
            serde_json::from_slice(bytes).unwrap_or_default();
        let mut index = Self::default();
        for (id, paths) in parsed {
            let Some(colour) = TagColour::from_id(&id) else {
                continue;
            };
            let listed = index.colours.entry(colour).or_default();
            for path in paths.into_iter().map(PathBuf::from) {
                if path.is_absolute() && listed.len() < PER_COLOUR_LIMIT {
                    listed.insert(path);
                }
            }
        }
        index.colours.retain(|_, listed| !listed.is_empty());
        index
    }

    pub fn to_json(&self) -> Vec<u8> {
        let plain: BTreeMap<&str, Vec<&str>> = self
            .colours
            .iter()
            .map(|(colour, listed)| {
                (
                    colour.id(),
                    listed.iter().filter_map(|path| path.to_str()).collect(),
                )
            })
            .collect();
        serde_json::to_vec_pretty(&plain).unwrap_or_default()
    }
}

#[derive(Default)]
struct Store {
    index: TagIndex,
    file: Option<PathBuf>,
    loaded: bool,
    dirty: bool,
}

static STORE: Mutex<Option<Store>> = Mutex::new(None);

/// Tests that use the shared list hold this so they don't interleave.
#[cfg(test)]
pub(crate) static TEST_LOCK: Mutex<()> = Mutex::new(());

fn with_store<T>(run: impl FnOnce(&mut Store) -> T) -> T {
    let mut guard = STORE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let store = guard.get_or_insert_with(Store::default);
    if !store.loaded {
        store.loaded = true;
        if let Some(file) = &store.file {
            store.index = read_file(file);
        }
    }
    run(store)
}

fn read_file(file: &Path) -> TagIndex {
    let small = std::fs::symlink_metadata(file)
        .is_ok_and(|metadata| metadata.is_file() && metadata.len() <= FILE_LIMIT);
    if !small {
        return TagIndex::default();
    }
    std::fs::read(file)
        .map(|bytes| TagIndex::from_json(&bytes))
        .unwrap_or_default()
}

/// Where the list is kept, normally `<data dir>/sfe/colour-tags.json`; it is
/// read on first use. Without a file the list lasts only while SFE runs.
pub fn use_file(file: Option<PathBuf>) {
    let mut guard = STORE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    *guard = Some(Store {
        file,
        ..Store::default()
    });
}

/// The app's file for the list.
pub fn default_file() -> PathBuf {
    glib::user_data_dir()
        .join(strata_core::product::DIR_NAME)
        .join("colour-tags.json")
}

pub fn record(path: &Path, colours: ColourSet) -> bool {
    with_store(|store| {
        let changed = store.index.record(path, colours);
        store.dirty |= changed;
        changed
    })
}

pub fn paths(colour: TagColour) -> Vec<PathBuf> {
    with_store(|store| store.index.paths(colour))
}

pub fn in_use() -> ColourSet {
    with_store(|store| store.index.in_use())
}

/// Writes the list if it changed since the last save. Blocking: call it off
/// the interface thread.
pub fn save() -> io::Result<()> {
    let (file, bytes) = match with_store(|store| {
        if !store.dirty {
            return None;
        }
        store.dirty = false;
        Some((store.file.clone(), store.index.to_json()))
    }) {
        Some((Some(file), bytes)) => (file, bytes),
        _ => return Ok(()),
    };
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let written = strata_core::storage::atomic_write(&file, &bytes);
    if written.is_err() {
        with_store(|store| store.dirty = true);
    }
    written
}

#[cfg(test)]
mod tests;
