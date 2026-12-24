// SPDX-License-Identifier: MIT

//! When photos and videos were taken. The file's own date answers first, and the date
//! from the camera follows for the files that have one.

use std::{
    collections::HashMap,
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use futures_channel::mpsc;
use futures_lite::StreamExt;

use super::is_photo_or_video;
pub use crate::sandbox::taken_date::WallTime;
use crate::sandbox::{Cancellation, taken_date::TakenDate};

const KEPT_DATES: usize = 50_000;
const FILE_DATES_AT_ONCE: usize = 512;
const ANSWER_EVERY: Duration = Duration::from_millis(250);

static KEPT: LazyLock<Mutex<HashMap<PathBuf, (Stamp, WallTime)>>> = LazyLock::new(Mutex::default);

/// Tells a file whose content changed since its date was read.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Stamp {
    inode: u64,
    size: u64,
    modified: (i64, i64),
}

pub type PhotoDates = Vec<(PathBuf, WallTime)>;

/// Dropping it stops the reading, and no more answers arrive.
pub struct Reading(Cancellation);

impl Drop for Reading {
    fn drop(&mut self) {
        self.0.cancel();
    }
}

/// Answers `arrived` with dates as they become known. A later date for the same path
/// replaces the earlier one; a file that cannot be read gets none.
pub fn read(paths: Vec<PathBuf>, arrived: impl Fn(PhotoDates) + 'static) -> Reading {
    let cancellation = Cancellation::default();
    let (answers, mut answered) = mpsc::unbounded();
    let stopped = cancellation.clone();
    gio::spawn_blocking(move || {
        let answer = |dates: PhotoDates| dates.is_empty() || answers.unbounded_send(dates).is_ok();
        if let Some(unread) = file_dates(&paths, &stopped, &answer) {
            camera_dates(unread, &stopped, &answer);
        }
    });
    let stopped = cancellation.clone();
    glib::spawn_future_local(async move {
        while let Some(dates) = answered.next().await {
            if stopped.is_cancelled() {
                break;
            }
            arrived(dates);
        }
    });
    Reading(cancellation)
}

struct Unread {
    path: PathBuf,
    stamp: Stamp,
    file_date: WallTime,
}

/// Dates that need no look inside a file. Returns the files that do.
fn file_dates(
    paths: &[PathBuf],
    stopped: &Cancellation,
    answer: &impl Fn(PhotoDates) -> bool,
) -> Option<Vec<Unread>> {
    let mut unread = Vec::new();
    for chunk in paths.chunks(FILE_DATES_AT_ONCE) {
        let mut dates = Vec::with_capacity(chunk.len());
        for path in chunk {
            if stopped.is_cancelled() {
                return None;
            }
            let Some((stamp, file_date)) = file_date(path) else {
                continue;
            };
            let known = kept()
                .get(path)
                .filter(|(kept, _)| *kept == stamp)
                .map(|(_, taken)| *taken);
            if known.is_none() && is_photo_or_video(path) {
                unread.push(Unread {
                    path: path.clone(),
                    stamp,
                    file_date,
                });
            }
            dates.push((path.clone(), known.unwrap_or(file_date)));
        }
        if !answer(dates) {
            return None;
        }
    }
    Some(unread)
}

fn camera_dates(unread: Vec<Unread>, stopped: &Cancellation, answer: &impl Fn(PhotoDates) -> bool) {
    let mut dates = Vec::new();
    let mut answered = Instant::now();
    for file in unread {
        if stopped.is_cancelled() {
            return;
        }
        // A failed read is tried again next time.
        if let Ok(taken) = probe(&file.path, stopped) {
            let date = taken
                .clock
                .or_else(|| taken.unix_seconds.and_then(local_clock))
                .unwrap_or(file.file_date);
            keep(file.path.clone(), file.stamp, date);
            if date != file.file_date {
                dates.push((file.path, date));
            }
        }
        if !dates.is_empty() && answered.elapsed() >= ANSWER_EVERY {
            if !answer(std::mem::take(&mut dates)) {
                return;
            }
            answered = Instant::now();
        }
    }
    answer(dates);
}

fn file_date(path: &Path) -> Option<(Stamp, WallTime)> {
    let metadata = fs::metadata(path).ok()?;
    let stamp = Stamp {
        inode: metadata.ino(),
        size: metadata.len(),
        modified: (metadata.mtime(), metadata.mtime_nsec()),
    };
    metadata
        .is_file()
        .then(|| local_clock(metadata.mtime()))
        .flatten()
        .map(|date| (stamp, date))
}

/// What a clock on the wall showed here at that moment.
pub fn local_clock(unix_seconds: i64) -> Option<WallTime> {
    let local = glib::DateTime::from_unix_local(unix_seconds).ok()?;
    let part = |value: i32| u8::try_from(value).ok();
    Some(WallTime {
        year: local.year(),
        month: part(local.month())?,
        day: part(local.day_of_month())?,
        hour: part(local.hour())?,
        minute: part(local.minute())?,
        second: part(local.second())?,
    })
}

fn kept() -> MutexGuard<'static, HashMap<PathBuf, (Stamp, WallTime)>> {
    KEPT.lock().unwrap_or_else(PoisonError::into_inner)
}

fn keep(path: PathBuf, stamp: Stamp, date: WallTime) {
    let mut kept = kept();
    if kept.len() >= KEPT_DATES {
        kept.clear();
    }
    kept.insert(path, (stamp, date));
}

#[cfg(not(any(test, feature = "test-support")))]
fn probe(path: &Path, stopped: &Cancellation) -> Result<TakenDate, String> {
    crate::sandbox::browser::taken_date(path, stopped)
}

#[cfg(any(test, feature = "test-support"))]
fn probe(path: &Path, _stopped: &Cancellation) -> Result<TakenDate, String> {
    let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
    let output = folder.path().join("result.json");
    crate::sandbox_helper::run(&[
        "taken-date".to_owned(),
        path.to_string_lossy().into_owned(),
        output.to_string_lossy().into_owned(),
        "0".to_owned(),
        "software".to_owned(),
    ])?;
    TakenDate::from_json(&fs::read(output).map_err(|error| error.to_string())?)
}

#[cfg(test)]
mod tests;
