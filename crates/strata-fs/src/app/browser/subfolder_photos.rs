// SPDX-License-Identifier: MIT

//! Lists the photos and videos of a folder's subfolders together with its own items.

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    path::Path,
    rc::Rc,
    time::{Duration, Instant},
};

use crate::{
    model::{EntryKind, FileEntry, Location},
    services::{
        DirectoryChange, DirectoryEvent, DirectoryRequest, LoadHandle, RequestId, SubfolderListing,
        SubfolderRequest, WatchRequest, is_photo_or_video,
    },
};

use super::{Browser, DIRECTORY_LOAD_TIME_BUDGET, directory_changes::removed_location};

/// How many photos and videos of subfolders a folder lists at most.
pub const SUBFOLDER_PHOTOS_LIMIT: usize = 10_000;
/// Folders past this number are read again only with the whole listing.
const WATCHED_FOLDERS: usize = 256;
const RELIST_DELAY: Duration = Duration::from_secs(1);
/// Relisting takes at most this part of the time while a tree keeps changing.
const RELIST_DUTY: u32 = 5;

/// What a folder shown by date asks of its listing.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PhotoListing {
    /// Its entries arrive with the dates of their files.
    pub dates: bool,
    pub subfolders: bool,
}

type Wanted = Rc<dyn Fn(&Location) -> PhotoListing>;

#[derive(Default)]
pub(super) struct SubfolderPhotos {
    wanted: RefCell<Option<Wanted>>,
    relists: RefCell<HashSet<usize>>,
    took: Cell<Duration>,
}

impl Browser {
    /// `wanted` answers for each folder as it is listed.
    pub fn set_photo_listing(
        self: &Rc<Self>,
        wanted: impl Fn(&Location) -> PhotoListing + 'static,
    ) {
        self.subfolder_photos.wanted.replace(Some(Rc::new(wanted)));
        self.update_subfolder_photos();
    }

    /// Lists the open folders again whose choice changed.
    pub fn update_subfolder_photos(self: &Rc<Self>) {
        for (depth, location) in self.open_locations() {
            if self.photo_listing(&location).subfolders != self.gathers_subfolders(depth) {
                self.refresh_column(depth);
            }
        }
    }

    pub fn gathers_subfolders(&self, depth: usize) -> bool {
        self.state.borrow().gathers(depth)
    }

    pub(super) fn photo_listing(&self, location: &Location) -> PhotoListing {
        let wanted = self.subfolder_photos.wanted.borrow().clone();
        let listing = wanted.map_or_else(PhotoListing::default, |wanted| wanted(location));
        PhotoListing {
            subfolders: listing.subfolders
                && !self.is_chooser_mode()
                && location.native_path().is_some(),
            ..listing
        }
    }

    /// The folder's own listing with its end held back until the subfolders are read.
    pub(super) fn enumerate_with_subfolders(
        self: &Rc<Self>,
        request: DirectoryRequest,
        emit: Rc<dyn Fn(DirectoryEvent)>,
    ) -> LoadHandle {
        let below = SubfolderRequest {
            location: request.location.clone(),
            include_metadata: request.include_metadata,
            max_entries: SUBFOLDER_PHOTOS_LIMIT,
            time_budget: DIRECTORY_LOAD_TIME_BUDGET,
        };
        let search = Rc::new(RefCell::new(None));
        let slot = search.clone();
        let weak = Rc::downgrade(self);
        let own = self.source.enumerate(
            request,
            Rc::new(move |event| {
                let finished = matches!(
                    event,
                    DirectoryEvent::Finished {
                        truncated: false,
                        ..
                    }
                );
                let Some(browser) = weak.upgrade().filter(|_| finished) else {
                    emit(event);
                    return;
                };
                let handle = browser.look_below(below.clone(), event, emit.clone());
                slot.replace(Some(handle));
            }),
        );
        LoadHandle::new(move || {
            drop(own);
            drop(search.take());
        })
    }

    fn look_below(
        self: &Rc<Self>,
        request: SubfolderRequest,
        finished: DirectoryEvent,
        emit: Rc<dyn Fn(DirectoryEvent)>,
    ) -> LoadHandle {
        let weak = Rc::downgrade(self);
        let started = Instant::now();
        let root = request.location.clone();
        let answer = move |listing: SubfolderListing| {
            let DirectoryEvent::Finished {
                request_id,
                can_trash,
                can_delete,
                ..
            } = finished
            else {
                return;
            };
            let Some(browser) = weak.upgrade() else {
                return;
            };
            browser.subfolder_photos.took.set(started.elapsed());
            let entries: Vec<_> = listing
                .entries
                .into_iter()
                .filter(|entry| browser.source.allows_entry(entry))
                .collect();
            browser.watch_photo_folders(request_id, &root, listing.folders);
            if !entries.is_empty() {
                emit(DirectoryEvent::Batch {
                    request_id,
                    entries,
                });
            }
            emit(DirectoryEvent::Finished {
                request_id,
                truncated: listing.truncated,
                can_trash,
                can_delete,
            });
        };
        self.source.enumerate_below(request, Rc::new(answer))
    }

    fn with_photo_folders<T>(
        &self,
        depth: usize,
        change: impl FnOnce(&mut HashMap<Location, LoadHandle>) -> T,
    ) -> Option<T> {
        let monitors = self.monitors.borrow();
        let mut folders = monitors.get(depth)?.photo_folders.borrow_mut();
        Some(change(&mut folders))
    }

    pub(super) fn forget_photo_folders(&self, depth: usize) {
        // Dropped after the borrow ends: a handle may report when it goes.
        drop(self.with_photo_folders(depth, std::mem::take));
    }

    fn watch_photo_folders(
        self: &Rc<Self>,
        request_id: RequestId,
        root: &Location,
        folders: Vec<Location>,
    ) {
        let Some(depth) = self.state.borrow().depth_for_request(request_id) else {
            return;
        };
        let watched = &folders[..folders.len().min(WATCHED_FOLDERS)];
        let mut kept = self
            .with_photo_folders(depth, std::mem::take)
            .unwrap_or_default();
        let mut watches = HashMap::new();
        for folder in watched {
            let watch = kept
                .remove(folder)
                .unwrap_or_else(|| self.watch_below(depth, root, folder));
            watches.insert(folder.clone(), watch);
        }
        drop(kept);
        drop(self.with_photo_folders(depth, |folders| std::mem::replace(folders, watches)));
        self.state
            .borrow_mut()
            .set_gathered_folders(depth, folders.into_iter().collect());
    }

    fn watch_below(
        self: &Rc<Self>,
        depth: usize,
        root: &Location,
        folder: &Location,
    ) -> LoadHandle {
        let weak = Rc::downgrade(self);
        let (root, watched) = (root.clone(), folder.clone());
        self.source.start_watch(
            WatchRequest {
                location: folder.clone(),
                include_hidden: true,
                began_on: None,
            },
            Rc::new(move |change| {
                if let Some(browser) = weak.upgrade() {
                    browser.change_below((depth, &root), &watched, change);
                }
            }),
            Rc::new(|_| {}),
        )
    }

    /// The column applies the change as one of its own when it is about a photo.
    fn change_below(
        self: &Rc<Self>,
        (depth, root): (usize, &Location),
        folder: &Location,
        change: DirectoryChange,
    ) {
        let current = self.location_at(depth).as_ref() == Some(root)
            && self.state.borrow().gathers_from(depth, folder);
        // The watch of the folder above reports what happens to the folder itself.
        if !current || removed_location(&change) == Some(folder) {
            return;
        }
        self.follow_photo_folders(depth, &change);
        let change = match change {
            DirectoryChange::Rescan => {
                self.relist_photos_soon(depth);
                return;
            }
            DirectoryChange::Upsert(entry) if !is_listed_photo(&entry) => return,
            DirectoryChange::Move { from, entry } if !is_listed_photo(&entry) => {
                DirectoryChange::Remove(from)
            }
            change => change,
        };
        self.handle_monitored_change(depth, root, change);
    }

    /// A subfolder that came, went or was renamed changes which photos are listed.
    pub(super) fn follow_photo_folders(self: &Rc<Self>, depth: usize, change: &DirectoryChange) {
        let relist = {
            let state = self.state.borrow();
            let known = |folder: &Location| state.gathers_from(depth, folder);
            let new = |entry: &FileEntry| {
                entry.kind == EntryKind::Directory && !entry.is_hidden && !known(&entry.location)
            };
            state.gathers(depth)
                && match change {
                    DirectoryChange::Upsert(entry) => new(entry),
                    DirectoryChange::Move { from, entry } => known(from) || new(entry),
                    DirectoryChange::Remove(folder) => known(folder),
                    DirectoryChange::Rescan => false,
                }
        };
        if relist {
            self.relist_photos_soon(depth);
        }
    }

    fn relist_photos_soon(self: &Rc<Self>, depth: usize) {
        if !self.subfolder_photos.relists.borrow_mut().insert(depth) {
            return;
        }
        let delay = RELIST_DELAY.max(self.subfolder_photos.took.get() * RELIST_DUTY);
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(delay, move || {
            let Some(browser) = weak.upgrade() else {
                return;
            };
            browser.subfolder_photos.relists.borrow_mut().remove(&depth);
            if !browser.gathers_subfolders(depth) {
                return;
            }
            if browser.settled(depth) && !browser.file_operation_defers_changes() {
                browser.refresh_column_preserving_entries(depth);
            } else {
                browser.relist_photos_soon(depth);
            }
        });
    }
}

fn is_listed_photo(entry: &FileEntry) -> bool {
    entry.kind == EntryKind::File
        && !entry.is_hidden
        && is_photo_or_video(Path::new(&entry.native_name))
}
