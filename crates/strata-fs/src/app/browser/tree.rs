// SPDX-License-Identifier: MIT

//! Lists folders in place, below their own row, and keeps them current.

use std::{cell::RefCell, collections::HashMap, rc::Rc};

use crate::{
    app::navigation::{EntrySpliceApplication, TreeRow},
    model::{FileEntry, Location},
    services::{DirectoryChange, DirectoryEvent, DirectoryRequest, LoadHandle, WatchRequest},
};

use super::{
    Browser, BrowserEvent, DIRECTORY_LOAD_TIME_BUDGET, MAX_DIRECTORY_ENTRIES,
    NATIVE_DIRECTORY_BATCH_SIZE, directory_changes::removed_location,
};

/// The listing and the watch of one folder open in place. Its column's monitor owns it.
#[derive(Default)]
pub(super) struct OpenFolder {
    _load: Option<LoadHandle>,
    watch: Option<LoadHandle>,
}

pub(super) type OpenFolders = RefCell<HashMap<Location, OpenFolder>>;

/// A folder of the column at `depth`, which lists `root`.
#[derive(Clone)]
struct Place {
    depth: usize,
    root: Location,
    folder: Location,
}

impl Browser {
    /// How the row stands in the tree, or `None` where folders do not open in place.
    pub fn tree_row(&self, depth: usize, position: usize) -> Option<TreeRow> {
        if !self.opens_in_place.get() || self.is_chooser_mode() {
            return None;
        }
        self.state.borrow().tree_row(depth, position)
    }

    pub fn tree_parent(&self, depth: usize, position: usize) -> Option<usize> {
        self.state.borrow().tree_parent(depth, position)
    }

    /// Opens the folder at `position` in place, or closes it when it is open.
    pub fn toggle_in_place(self: &Rc<Self>, depth: usize, position: usize) {
        let Some(open) = self.tree_row(depth, position).and_then(|row| row.open) else {
            return;
        };
        let Some(folder) = self.entry_at(depth, position) else {
            return;
        };
        self.drain_publish(depth);
        if open {
            let application = self
                .state
                .borrow_mut()
                .close_in_place(depth, &folder.location);
            self.publish_tree_change(depth, application);
        } else {
            self.list_in_place(depth, folder.location);
        }
    }

    /// Whether the view shows folders opened in place. Turning it off closes them, so
    /// a view turns it off before it groups or rebuilds its rows.
    pub fn set_opens_in_place(self: &Rc<Self>, enabled: bool) {
        if self.opens_in_place.replace(enabled) && !enabled {
            self.close_tree();
        }
    }

    fn close_tree(self: &Rc<Self>) {
        for (depth, _) in self.open_locations() {
            if !self.state.borrow().has_tree(depth) {
                continue;
            }
            self.drain_publish(depth);
            let application = self.state.borrow_mut().close_tree(depth);
            self.publish_tree_change(depth, application);
        }
    }

    /// The items of a folder leave with it when hidden files stop showing.
    pub(super) fn close_hidden_folders(self: &Rc<Self>) {
        for (depth, _) in self.open_locations() {
            let hidden = self.state.borrow().open_hidden_folders(depth);
            for folder in hidden {
                self.drain_publish(depth);
                let application = self.state.borrow_mut().close_in_place(depth, &folder);
                self.publish_tree_change(depth, application);
            }
        }
    }

    pub(super) fn reopen_tree(self: &Rc<Self>, depth: usize) {
        if !self.opens_in_place.get() {
            return;
        }
        let folders = self.state.borrow_mut().take_folders_to_reopen(depth);
        for folder in folders {
            self.list_in_place(depth, folder);
        }
    }

    fn publish_tree_change(self: &Rc<Self>, depth: usize, application: EntrySpliceApplication) {
        self.forget_closed_folders(depth);
        self.publish_live_change(depth, application, false);
        self.emit(BrowserEvent::TreeChanged { depth });
    }

    fn with_open_folders<T>(
        &self,
        depth: usize,
        read: impl FnOnce(&mut HashMap<Location, OpenFolder>) -> T,
    ) -> Option<T> {
        let monitors = self.monitors.borrow();
        let mut folders = monitors.get(depth)?.open_folders.borrow_mut();
        Some(read(&mut folders))
    }

    pub(super) fn forget_closed_folders(&self, depth: usize) {
        // Dropped only after the borrows end: a handle may report when it goes.
        let closed = self.with_open_folders(depth, |folders| {
            let state = self.state.borrow();
            let (kept, closed): (HashMap<_, _>, HashMap<_, _>) = std::mem::take(folders)
                .into_iter()
                .partition(|(folder, open)| {
                    open.watch.is_none() || state.has_open_folder(depth, folder)
                });
            *folders = kept;
            closed
        });
        drop(closed);
    }

    fn list_in_place(self: &Rc<Self>, depth: usize, folder: Location) {
        let Some(root) = self.location_at(depth) else {
            return;
        };
        let place = Place {
            depth,
            root,
            folder,
        };
        self.forget_closed_folders(depth);
        // A source may answer before `enumerate` returns.
        self.with_open_folders(depth, |folders| {
            folders.entry(place.folder.clone()).or_default();
        });
        let listed = RefCell::new(Vec::new());
        let weak = Rc::downgrade(self);
        let answered = place.clone();
        let emit = Rc::new(move |event| match event {
            DirectoryEvent::Batch { entries, .. } => listed.borrow_mut().extend(entries),
            DirectoryEvent::Finished { .. } => {
                if let Some(browser) = weak.upgrade() {
                    browser.show_in_place(&answered, listed.take());
                }
            }
            _ => {}
        });
        let include_metadata = self
            .state
            .borrow()
            .column_preferences(depth)
            .is_some_and(|preferences| preferences.sort_key.uses_file_stat());
        let load = self.source.enumerate(
            DirectoryRequest {
                id: self.new_request_id(),
                location: place.folder.clone(),
                batch_size: NATIVE_DIRECTORY_BATCH_SIZE,
                include_metadata,
                max_entries: MAX_DIRECTORY_ENTRIES,
                time_budget: DIRECTORY_LOAD_TIME_BUDGET,
                background: false,
            },
            emit,
        );
        let replaced = self.with_open_folders(depth, |folders| {
            folders
                .entry(place.folder.clone())
                .or_default()
                ._load
                .replace(load)
        });
        drop(replaced);
    }

    fn show_in_place(self: &Rc<Self>, place: &Place, entries: Vec<FileEntry>) {
        if !self.opens_in_place.get() {
            return;
        }
        self.drain_publish(place.depth);
        let before = self.selection_at(place.depth);
        let entries = entries
            .into_iter()
            .filter(|entry| self.source.allows_entry(entry))
            .collect();
        let application =
            self.state
                .borrow_mut()
                .open_in_place(place.depth, &place.root, &place.folder, entries);
        if !self
            .state
            .borrow()
            .has_open_folder(place.depth, &place.folder)
        {
            return;
        }
        self.watch_in_place(place);
        self.publish_tree_change(place.depth, application);
        if self.selection_at(place.depth) != before {
            self.publish_completed_selection(place.depth);
        }
        self.ensure_sorted_after_load(place.depth);
        self.reopen_tree(place.depth);
    }

    fn selection_at(&self, depth: usize) -> (Option<Location>, Vec<Location>) {
        let state = self.state.borrow();
        let cursor = state.columns.get(depth).and_then(|column| {
            let entry = column.entries.get(column.selected?)?;
            Some(entry.location.clone())
        });
        let selected = state.filled_entries(depth).into_iter();
        (cursor, selected.map(|entry| entry.location).collect())
    }

    fn watch_in_place(self: &Rc<Self>, place: &Place) {
        let watched = self
            .with_open_folders(place.depth, |folders| {
                folders
                    .get(&place.folder)
                    .is_none_or(|open| open.watch.is_some())
            })
            .unwrap_or(true);
        if watched {
            return;
        }
        let weak = Rc::downgrade(self);
        let changed = place.clone();
        let watch = self.source.start_watch(
            WatchRequest {
                location: place.folder.clone(),
                include_hidden: true,
                began_on: None,
            },
            Rc::new(move |change| {
                if let Some(browser) = weak.upgrade() {
                    browser.change_in_place(&changed, change);
                }
            }),
            Rc::new(|_| {}),
        );
        self.with_open_folders(place.depth, |folders| {
            if let Some(open) = folders.get_mut(&place.folder) {
                open.watch = Some(watch);
            }
        });
    }

    /// The column applies the change as one of its own; the state puts it in its folder.
    fn change_in_place(self: &Rc<Self>, place: &Place, change: DirectoryChange) {
        let current = self.location_at(place.depth).as_ref() == Some(&place.root)
            && self
                .state
                .borrow()
                .has_open_folder(place.depth, &place.folder);
        // The watch of the folder above reports what happens to the folder itself.
        if !current || removed_location(&change) == Some(&place.folder) {
            return;
        }
        if matches!(change, DirectoryChange::Rescan) {
            self.list_in_place(place.depth, place.folder.clone());
            return;
        }
        self.handle_monitored_change(place.depth, &place.root, change);
    }
}
