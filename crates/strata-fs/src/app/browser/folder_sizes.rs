// SPDX-License-Identifier: MIT

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    path::Path,
    rc::Rc,
    time::Duration,
};

use gio::glib;

use crate::{
    adapters::mount_watch,
    app::navigation::{NavigationState, in_order},
    model::{Location, MetadataValue, SortKey},
    services::{
        MetadataUpdate, RequestId,
        file_activity::EndedOperation,
        folder_sizes::{self, Changed, Measurement},
    },
};

use super::{Browser, BrowserEvent, SortOrigin};

/// Totals arrive one by one; the list moves once for all that came in this time.
const RESORT_DELAY: Duration = Duration::from_millis(400);

/// The folder totals a list shows. Each total lands in its entry's `size`.
#[derive(Default)]
pub(super) struct FolderSizes {
    wanted: Cell<bool>,
    jobs: RefCell<HashMap<(usize, Location), Job>>,
    resort: RefCell<Option<glib::SourceId>>,
}

/// Kept after an answerless measurement too, so a visible folder is tried once.
struct Job {
    directory: RequestId,
    _measurement: Measurement,
}

impl FolderSizes {
    pub(super) fn clear(&self) {
        self.jobs.borrow_mut().clear();
        if let Some(source) = self.resort.borrow_mut().take() {
            source.remove();
        }
    }

    pub(super) fn retain_listed(&self, state: &NavigationState) {
        self.jobs
            .borrow_mut()
            .retain(|(depth, _), job| state.request_id_for_depth(*depth) == Some(job.directory));
    }
}

impl Drop for FolderSizes {
    fn drop(&mut self) {
        self.clear();
    }
}

impl Browser {
    /// Whether folders get a total as they come into view. Off forgets the totals shown.
    pub fn set_folder_sizes(self: &Rc<Self>, wanted: bool) {
        if self.folder_sizes.wanted.replace(wanted) == wanted {
            return;
        }
        if wanted {
            self.emit(BrowserEvent::FolderCountsInvalidated);
            return;
        }
        self.folder_sizes.clear();
        for (depth, updates) in self.reset_folder_sizes(|_| true) {
            self.emit(BrowserEvent::MetadataFilled { depth, updates });
            self.schedule_size_sort(depth);
        }
    }

    pub fn measures_folder_sizes(&self) -> bool {
        self.folder_sizes.wanted.get()
    }

    /// Measures the folders in view, given with their positions, and stops measuring those
    /// that left it.
    pub fn measure_visible_folders(self: &Rc<Self>, depth: usize, visible: Vec<(usize, Location)>) {
        let Some(directory) = self.state.borrow().request_id_for_depth(depth) else {
            return;
        };
        let shown: HashSet<&Location> = visible.iter().map(|(_, location)| location).collect();
        let mut jobs = self.folder_sizes.jobs.borrow_mut();
        jobs.retain(|(job_depth, location), job| {
            *job_depth != depth || (job.directory == directory && shown.contains(location))
        });
        let mounts = std::cell::LazyCell::new(mount_watch::latest);
        for (position, location) in visible {
            let key = (depth, location);
            let Some(path) = key.1.native_path().map(Path::to_owned) else {
                continue;
            };
            if jobs.contains_key(&key) || !mounts.measurable(&path) {
                continue;
            }
            let browser = Rc::downgrade(self);
            let location = key.1.clone();
            let measurement = folder_sizes::measure(path, move |bytes| {
                if let Some(browser) = browser.upgrade() {
                    browser.show_folder_size((depth, directory), (position, location), bytes);
                }
            });
            jobs.insert(
                key,
                Job {
                    directory,
                    _measurement: measurement,
                },
            );
        }
    }

    pub(super) fn show_folder_size(
        self: &Rc<Self>,
        (depth, directory): (usize, RequestId),
        (position, location): (usize, Location),
        bytes: u64,
    ) {
        if self.state.borrow().request_id_for_depth(depth) != Some(directory) {
            return;
        }
        let key = (depth, location);
        self.folder_sizes.jobs.borrow_mut().remove(&key);
        let Some((position, entry)) = self.resolve_entry_at(depth, position, &key.1) else {
            return;
        };
        if !entry.is_directory() {
            return;
        }
        self.apply_thumbnail_metadata(depth, position, size_update(key.1, bytes));
        self.schedule_size_sort(depth);
    }

    /// The user asked for a fresh listing, so its folders are measured again.
    pub fn forget_folder_sizes(&self) {
        let folder = self.active_location();
        if let Some(path) = folder.as_ref().and_then(Location::native_path) {
            folder_sizes::forget_inside(path);
        }
    }

    pub(super) fn invalidate_folder_sizes(&self, ended: &EndedOperation) {
        folder_sizes::forget_changed(ended);
        if !self.measures_folder_sizes() {
            return;
        }
        let changed = Changed::new(ended);
        let affected = |location: &Location| {
            location
                .native_path()
                .is_some_and(|path| changed.affects(path))
        };
        self.folder_sizes
            .jobs
            .borrow_mut()
            .retain(|(_, location), _| !affected(location));
        // Rows keep the old total on screen until the new one arrives.
        self.reset_folder_sizes(affected);
        self.emit(BrowserEvent::FolderCountsInvalidated);
    }

    fn reset_folder_sizes(
        &self,
        affected: impl Fn(&Location) -> bool,
    ) -> Vec<(usize, Vec<(usize, crate::model::FileEntry)>)> {
        let mut state = self.state.borrow_mut();
        let mut reset = Vec::new();
        for (depth, column) in state.columns.iter_mut().enumerate() {
            let updates: Vec<_> = column
                .entries
                .iter_mut()
                .enumerate()
                .filter(|(_, entry)| {
                    entry.is_directory()
                        && entry.size != MetadataValue::Unknown
                        && affected(&entry.location)
                })
                .map(|(position, entry)| {
                    entry.size = MetadataValue::Unknown;
                    (position, entry.clone())
                })
                .collect();
            if !updates.is_empty() {
                reset.push((depth, updates));
            }
        }
        reset
    }

    fn schedule_size_sort(self: &Rc<Self>, depth: usize) {
        let sorts_by_size = self
            .requested_column_preferences(depth)
            .is_some_and(|preferences| preferences.sort_key == SortKey::Size);
        if !sorts_by_size || self.folder_sizes.resort.borrow().is_some() {
            return;
        }
        let browser = Rc::downgrade(self);
        let source = glib::timeout_add_local_once(RESORT_DELAY, move || {
            if let Some(browser) = browser.upgrade() {
                browser.folder_sizes.resort.borrow_mut().take();
                browser.sort_by_known_sizes(depth);
            }
        });
        self.folder_sizes.resort.replace(Some(source));
    }

    fn sort_by_known_sizes(self: &Rc<Self>, depth: usize) {
        if self.sort_in_flight() {
            self.schedule_size_sort(depth);
            return;
        }
        let sorted = {
            let state = self.state.borrow();
            let (Some(column), Some(preferences)) =
                (state.columns.get(depth), state.column_preferences(depth))
            else {
                return;
            };
            preferences.sort_key != SortKey::Size || in_order(&column.entries, preferences)
        };
        if !sorted {
            self.apply_column_preferences(depth, SortOrigin::Followed, |_| {});
        }
    }
}

fn size_update(location: Location, bytes: u64) -> MetadataUpdate {
    MetadataUpdate {
        location,
        size: MetadataValue::Known(bytes),
        modified_unix_seconds: MetadataValue::Unknown,
        created_unix_seconds: MetadataValue::Unknown,
        mode: MetadataValue::Unknown,
        image_dimensions: MetadataValue::Unknown,
        child_count: MetadataValue::Unknown,
        duration_seconds: MetadataValue::Unknown,
        listable: MetadataValue::Unknown,
    }
}
