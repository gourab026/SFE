// SPDX-License-Identifier: MIT

//! What fills each drive and how its free space moved. The answers come from counts the
//! user asked for and from one free space record a day, kept between runs.

use std::{collections::BTreeMap, path::PathBuf};

use serde::{Deserialize, Serialize};

mod count;
mod identity;
mod store;
mod trash;

pub use count::{Request, count};
pub use identity::drive_key;
pub use store::{Saved, change, load, note_free};
pub use trash::{TrashSize, trash_size};

/// Local calendar days since 1970-01-01.
pub type Day = i64;

const SECONDS_PER_DAY: i64 = 24 * 60 * 60;
/// How many days of free space are shown and kept.
pub const FREE_DAYS: i64 = 30;
/// How many days of changed files a count holds.
pub const CHANGED_DAYS: usize = 7;
const WEEK: Day = 7;
const COUNTS_KEPT: usize = 10;
/// Smaller differences are the noise of a running system.
const SAME_BYTES: u64 = 1024 * 1024;

pub fn day_of(at: &glib::DateTime) -> Day {
    (at.to_unix() + at.utc_offset().as_seconds()).div_euclid(SECONDS_PER_DAY)
}

/// The date of `day`, to be shown without its time.
pub fn date_of(day: Day) -> Option<glib::DateTime> {
    glib::DateTime::from_unix_utc(day * SECONDS_PER_DAY).ok()
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum FileKind {
    Videos,
    Pictures,
    Audio,
    Documents,
    Archives,
    Code,
    Apps,
    Other,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct FolderUse {
    /// A `file:` address, so that names which are not text survive.
    pub uri: String,
    pub bytes: u64,
}

impl FolderUse {
    pub fn path(&self) -> Option<PathBuf> {
        glib::filename_from_uri(&self.uri)
            .ok()
            .map(|(path, _)| path)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct KindUse {
    pub kind: FileKind,
    pub files: u64,
    pub bytes: u64,
}

/// One reading of a whole drive.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct Count {
    /// In seconds since 1970.
    pub at: i64,
    pub day: Day,
    pub files: u64,
    pub bytes: u64,
    /// Files and folders that could not be read.
    pub unreadable: u64,
    /// Largest first. Smaller folders than the last one may be missing.
    pub folders: Vec<FolderUse>,
    /// Largest first.
    pub kinds: Vec<KindUse>,
    /// Files changed on each of the days up to `day`, oldest first. Empty on a drive
    /// without the user's own files.
    pub changed: Vec<u64>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Growth {
    New,
    Same,
    Bigger(u64),
    Smaller(u64),
}

impl Growth {
    pub fn between(before: u64, now: u64) -> Self {
        match now.abs_diff(before) {
            difference if difference < SAME_BYTES => Self::Same,
            difference if now > before => Self::Bigger(difference),
            difference => Self::Smaller(difference),
        }
    }
}

impl Count {
    /// How `folder` changed since `earlier`; `None` when that count does not tell.
    pub fn growth_since(&self, earlier: &Self, folder: &FolderUse) -> Option<Growth> {
        let before = earlier.folders.iter().find(|known| known.uri == folder.uri);
        match before {
            Some(before) => Some(Growth::between(before.bytes, folder.bytes)),
            None if earlier.folders.len() < count::FOLDERS_KEPT => Some(Growth::New),
            None => None,
        }
    }
}

/// What is known about one drive.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct Drive {
    /// Free bytes by day.
    pub free: BTreeMap<Day, u64>,
    /// Oldest first, at most one a day.
    pub counts: Vec<Count>,
}

/// The count to compare the newest one with.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Baseline<'a> {
    pub count: &'a Count,
    pub is_a_week_old: bool,
}

impl Drive {
    pub fn latest(&self) -> Option<&Count> {
        self.counts.last()
    }

    /// The count made closest to a week before the newest one.
    pub fn baseline(&self) -> Option<Baseline<'_>> {
        let (latest, earlier) = self.counts.split_last()?;
        let off_by = |count: &Count| (latest.day - count.day - WEEK).abs();
        let count = earlier.iter().min_by_key(|count| off_by(count))?;
        Some(Baseline {
            count,
            is_a_week_old: off_by(count) <= 1,
        })
    }

    pub fn add_count(&mut self, count: Count) {
        self.counts.retain(|known| known.day != count.day);
        self.counts.push(count);
        self.counts.sort_by_key(|count| count.day);
        let surplus = self.counts.len().saturating_sub(COUNTS_KEPT);
        self.counts.drain(..surplus);
    }

    /// The free space of the last days, ending with `free` today.
    pub fn free_line(&self, today: Day, free: u64) -> Vec<(Day, u64)> {
        let mut line: Vec<_> = self
            .free
            .range(today - FREE_DAYS..today)
            .map(|(day, free)| (*day, *free))
            .collect();
        line.push((today, free));
        line
    }
}

/// What the last look for unused files found.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct CleanUp {
    /// In seconds since 1970.
    pub at: i64,
    pub bytes: u64,
}

#[cfg(test)]
mod tests;
