// SPDX-License-Identifier: MIT

//! The date every entry of one listing is known by, read in the background.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::PathBuf,
    rc::Rc,
    time::Duration,
};

use gtk::glib;

use super::plan::Dated;
use crate::{
    model::{FileEntry, MetadataValue},
    services::photo_dates::{self, Reading, WallTime},
};

/// Joins the batches of a loading folder into few readings.
const ASK_DELAY: Duration = Duration::from_millis(60);

/// Tells a changed file; a value still missing on either side says nothing.
#[derive(Clone, Copy, Default)]
struct Stamp {
    size: Option<u64>,
    modified: Option<i64>,
}

impl Stamp {
    fn of(entry: &FileEntry) -> Self {
        Self {
            size: known(&entry.size),
            modified: known(&entry.modified_unix_seconds),
        }
    }

    fn differs(self, other: Self) -> bool {
        differ(self.size, other.size) || differ(self.modified, other.modified)
    }

    fn or(self, other: Self) -> Self {
        Self {
            size: self.size.or(other.size),
            modified: self.modified.or(other.modified),
        }
    }
}

fn known<T: Copy>(value: &MetadataValue<T>) -> Option<T> {
    match value {
        MetadataValue::Known(value) => Some(*value),
        MetadataValue::Unknown | MetadataValue::Unavailable => None,
    }
}

fn differ<T: PartialEq>(left: Option<T>, right: Option<T>) -> bool {
    left.zip(right).is_some_and(|(left, right)| left != right)
}

#[derive(Default)]
pub(super) struct Dates {
    read: RefCell<HashMap<PathBuf, WallTime>>,
    asked: RefCell<HashMap<PathBuf, Stamp>>,
    waiting: RefCell<Vec<PathBuf>>,
    scheduled: Cell<bool>,
    readings: RefCell<Vec<Reading>>,
}

impl Dates {
    /// The entry's group and date as known now; an unread file is asked for.
    pub(super) fn of(&self, entry: &FileEntry) -> Dated {
        if entry.is_directory() {
            return Dated {
                folder: true,
                date: None,
            };
        }
        let read = entry.location.native_path().and_then(|path| {
            self.ask(path, Stamp::of(entry));
            self.read.borrow().get(path).copied()
        });
        let listed = || known(&entry.modified_unix_seconds).and_then(photo_dates::local_clock);
        Dated {
            folder: false,
            date: read.or_else(listed),
        }
    }

    fn ask(&self, path: &std::path::Path, stamp: Stamp) {
        let mut asked = self.asked.borrow_mut();
        match asked.get_mut(path) {
            Some(before) if before.differs(stamp) => *before = stamp,
            Some(before) => {
                *before = before.or(stamp);
                return;
            }
            None => {
                asked.insert(path.to_path_buf(), stamp);
            }
        }
        self.waiting.borrow_mut().push(path.to_path_buf());
    }

    /// Starts reading what was asked for. `arrived` runs whenever dates came in.
    pub(super) fn read_asked(self: &Rc<Self>, arrived: impl Fn() + 'static) {
        if self.waiting.borrow().is_empty() || self.scheduled.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(ASK_DELAY, move || {
            let Some(dates) = weak.upgrade() else {
                return;
            };
            dates.scheduled.set(false);
            let paths = dates.waiting.take();
            if paths.is_empty() {
                return;
            }
            let reading = photo_dates::read(paths, move |read| {
                if let Some(dates) = weak.upgrade() {
                    dates.read.borrow_mut().extend(read);
                    arrived();
                }
            });
            dates.readings.borrow_mut().push(reading);
        });
    }

    /// The listing emptied. Known dates stay for its return.
    pub(super) fn stop(&self) {
        self.readings.take();
        self.waiting.take();
        self.asked.take();
    }
}
