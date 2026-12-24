// SPDX-License-Identifier: MIT

//! The space folders take, for the list's Size column: measured a few at a time and kept
//! until the folder changes. Call it on the interface thread.

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet, VecDeque},
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use gio::glib;

use super::{disk_usage, file_activity::EndedOperation};

const WORKERS: usize = 2;
const KEPT_TOTALS: usize = 4_096;

thread_local! {
    static SIZES: RefCell<Sizes> = RefCell::new(Sizes::default());
}

/// Tells a folder that gained, lost or renamed an item since it was measured.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Stamp {
    device: u64,
    inode: u64,
    modified: (i64, i64),
}

#[derive(Clone, Copy)]
struct Total {
    stamp: Stamp,
    bytes: u64,
}

struct Job {
    path: PathBuf,
    cancelled: Arc<AtomicBool>,
    done: Box<dyn FnOnce(u64)>,
}

#[derive(Default)]
struct Sizes {
    kept: HashMap<PathBuf, Total>,
    waiting: VecDeque<Job>,
    running: usize,
}

/// Dropping it stops the measurement, and its answer never arrives.
pub struct Measurement(Arc<AtomicBool>);

impl Drop for Measurement {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// Answers `done` later with the space `path` takes. A link, or a folder that cannot be
/// read, never answers.
pub fn measure(path: PathBuf, done: impl FnOnce(u64) + 'static) -> Measurement {
    let cancelled = Arc::new(AtomicBool::new(false));
    let job = Job {
        path,
        cancelled: cancelled.clone(),
        done: Box::new(done),
    };
    let kept = SIZES.with_borrow(|sizes| sizes.kept.get(&job.path).copied());
    match kept {
        Some(total) => confirm(job, total),
        None => enqueue(job),
    }
    Measurement(cancelled)
}

/// Forgets the totals an operation changed.
pub fn forget_changed(ended: &EndedOperation) {
    let changed = Changed::new(ended);
    SIZES.with_borrow_mut(|sizes| sizes.kept.retain(|path, _| !changed.affects(path)));
}

/// Forgets the totals inside `folder`, whose user asked for a fresh listing.
pub fn forget_inside(folder: &Path) {
    SIZES.with_borrow_mut(|sizes| sizes.kept.retain(|path, _| !path.starts_with(folder)));
}

/// The folders whose total an operation changed: every folder above an item it touched,
/// and everything inside a merged one.
pub struct Changed<'a> {
    above: HashSet<&'a Path>,
    trees: &'a HashSet<PathBuf>,
}

impl<'a> Changed<'a> {
    pub fn new(ended: &'a EndedOperation) -> Self {
        Self {
            above: ended
                .roots
                .iter()
                .chain(&ended.folders)
                .chain(&ended.trees)
                .flat_map(|path| path.ancestors())
                .collect(),
            trees: &ended.trees,
        }
    }

    pub fn affects(&self, path: &Path) -> bool {
        self.above.contains(path) || path.ancestors().any(|parent| self.trees.contains(parent))
    }
}

/// Only looks at the folder itself, so it does not wait behind long measurements.
fn confirm(job: Job, total: Total) {
    glib::spawn_future_local(async move {
        let path = job.path.clone();
        let stamp = gio::spawn_blocking(move || stamp(&path))
            .await
            .ok()
            .flatten();
        if stamp == Some(total.stamp) {
            answer(job, total.bytes);
        } else {
            enqueue(job);
        }
    });
}

fn enqueue(job: Job) {
    SIZES.with_borrow_mut(|sizes| sizes.waiting.push_back(job));
    start_waiting();
}

fn start_waiting() {
    while let Some(job) = SIZES.with_borrow_mut(Sizes::take_next) {
        glib::spawn_future_local(async move {
            let path = job.path.clone();
            let cancelled = job.cancelled.clone();
            let total = gio::spawn_blocking(move || total(&path, &cancelled))
                .await
                .ok()
                .flatten();
            SIZES.with_borrow_mut(|sizes| {
                sizes.running -= 1;
                if let Some(total) = total
                    && !job.cancelled.load(Ordering::Relaxed)
                {
                    sizes.keep(job.path.clone(), total);
                }
            });
            if let Some(total) = total {
                answer(job, total.bytes);
            }
            start_waiting();
        });
    }
}

fn answer(job: Job, bytes: u64) {
    if !job.cancelled.load(Ordering::Relaxed) {
        (job.done)(bytes);
    }
}

impl Sizes {
    fn take_next(&mut self) -> Option<Job> {
        self.waiting
            .retain(|job| !job.cancelled.load(Ordering::Relaxed));
        if self.running >= WORKERS {
            return None;
        }
        let job = self.waiting.pop_front()?;
        self.running += 1;
        Some(job)
    }

    fn keep(&mut self, path: PathBuf, total: Total) {
        if self.kept.len() >= KEPT_TOTALS {
            self.kept.clear();
        }
        self.kept.insert(path, total);
    }
}

fn total(path: &Path, cancelled: &AtomicBool) -> Option<Total> {
    // Read first: a change during the scan then makes the total out of date.
    let stamp = stamp(path)?;
    let report = disk_usage::scan(path, cancelled, &mut |_| {}).ok()??;
    Some(Total {
        stamp,
        bytes: report.root.bytes,
    })
}

fn stamp(path: &Path) -> Option<Stamp> {
    let metadata = fs::symlink_metadata(path).ok()?;
    metadata.is_dir().then(|| Stamp {
        device: metadata.dev(),
        inode: metadata.ino(),
        modified: (metadata.mtime(), metadata.mtime_nsec()),
    })
}

#[cfg(test)]
mod tests;
