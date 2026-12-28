// SPDX-License-Identifier: MIT

//! Free up space: finds thumbnails, app caches, old downloads and rebuildable
//! project folders in the home folder that can go to the Trash. It only reads;
//! moving is the caller's.
//!
//! Every root must be a real folder inside the home folder, owned by the same
//! user. Links are never followed and other drives are never entered.

use std::{
    collections::HashSet,
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant, SystemTime},
};

mod developer;

/// Downloads not changed for this long are offered.
pub const OLD_DOWNLOAD_AGE: Duration = Duration::from_secs(90 * 24 * 60 * 60);
/// A cache written this recently probably belongs to a running app.
pub const IN_USE_WINDOW: Duration = Duration::from_secs(60 * 60);
/// Smaller app caches and project folders are left out so the list stays short.
pub const MIN_CACHE_SIZE: u64 = 1024 * 1024;
/// The most items listed in each group, largest first.
pub const MAX_ITEMS: usize = 300;
const TIME_BUDGET: Duration = Duration::from_secs(20);
const ENTRY_BUDGET: usize = 2_000_000;
const PARTIAL_DOWNLOADS: [&str; 4] = [".part", ".crdownload", ".download", ".partial"];

/// Where to look; [`Roots::current`] gives the user's own folders.
#[derive(Clone, Debug)]
pub struct Roots {
    pub home: PathBuf,
    pub cache: PathBuf,
    pub downloads: Option<PathBuf>,
    pub trash: PathBuf,
    /// Folders inside `cache` that are never offered, such as SFE's own.
    pub keep: Vec<PathBuf>,
}

impl Roots {
    pub fn current() -> Self {
        let cache = glib::user_cache_dir();
        Self {
            home: glib::home_dir(),
            keep: vec![cache.join(strata_core::product::DIR_NAME)],
            cache,
            downloads: glib::user_special_dir(glib::UserDirectory::Downloads),
            trash: glib::user_data_dir().join("Trash").join("files"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    Thumbnails,
    AppCache,
    OldDownload,
    ProjectFolder,
}

/// One item as the scan saw it, so a later change can be noticed before moving it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub kind: Kind,
    pub path: PathBuf,
    /// Space it takes on disk.
    pub size: u64,
    /// The scan ran out of time or hit unreadable folders, so `size` is a minimum.
    pub at_least: bool,
    /// Something inside changed within [`IN_USE_WINDOW`].
    pub in_use: bool,
    /// The newest change found inside.
    pub changed: SystemTime,
    /// The project a [`Kind::ProjectFolder`] belongs to.
    pub project: Option<PathBuf>,
    identity: (u64, u64),
}

impl Item {
    /// Still the same item, at the same place, and not replaced by a link.
    pub fn unchanged(&self) -> bool {
        fs::symlink_metadata(&self.path).is_ok_and(|metadata| {
            !metadata.file_type().is_symlink() && (metadata.dev(), metadata.ino()) == self.identity
        })
    }

    /// A project may have changed around the folder, or its files been added to Git.
    fn still_offered(&self) -> bool {
        self.unchanged()
            && (self.kind != Kind::ProjectFolder
                || developer::is_rebuildable(&self.path, &AtomicBool::new(false)))
    }
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub items: Vec<Item>,
    /// Space the home Trash takes.
    pub trash_size: u64,
    /// Groups not looked at because their folder failed the safety checks.
    pub skipped: Vec<Kind>,
}

impl Report {
    pub fn of(&self, kind: Kind) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(move |item| item.kind == kind)
    }
}

/// Looks through `roots`; `None` when cancelled. `progress` hears how many
/// items were measured so far.
pub fn scan(
    roots: &Roots,
    now: SystemTime,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(usize),
) -> Option<Report> {
    let home = fs::canonicalize(&roots.home).ok();
    let owner = fs::metadata(&roots.home)
        .map(|metadata| metadata.uid())
        .ok();
    let checked = |root: &Path| {
        home.as_deref()
            .zip(owner)
            .and_then(|(home, owner)| safe_root(root, home, owner))
    };
    let mut scan = Scan {
        report: Report::default(),
        budget: Budget::new(),
        now,
        cancel,
        progress,
    };
    match checked(&roots.cache) {
        Some(cache) => scan.caches(&cache, &roots.keep)?,
        None => scan
            .report
            .skipped
            .extend([Kind::Thumbnails, Kind::AppCache]),
    }
    match roots.downloads.as_deref().map(checked) {
        Some(Some(downloads)) => scan.downloads(&downloads)?,
        Some(None) => scan.report.skipped.push(Kind::OldDownload),
        None => {}
    }
    if let Some(trash) = checked(&roots.trash) {
        scan.report.trash_size = children(&trash.path, trash.dev)
            .map(|(path, metadata)| measure(&path, &metadata, &mut scan.budget).size)
            .sum();
    }
    if let Some(home) = home.as_deref().and_then(checked_home) {
        scan.project_folders(&home)?;
    }
    Some(scan.finish())
}

struct Scan<'a> {
    report: Report,
    budget: Budget,
    now: SystemTime,
    cancel: &'a AtomicBool,
    progress: &'a mut dyn FnMut(usize),
}

impl Scan<'_> {
    fn caches(&mut self, cache: &CheckedRoot, keep: &[PathBuf]) -> Option<()> {
        let keep: Vec<PathBuf> = keep.iter().map(|path| resolved(path)).collect();
        for (path, metadata) in children(&cache.path, cache.dev) {
            if self.cancel.load(Ordering::Relaxed) {
                return None;
            }
            if keep.contains(&resolved(&path)) {
                continue;
            }
            let kind = if path.file_name().is_some_and(|name| name == "thumbnails") {
                Kind::Thumbnails
            } else {
                Kind::AppCache
            };
            let measured = measure(&path, &metadata, &mut self.budget);
            if measured.other_drive || (kind == Kind::AppCache && measured.size < MIN_CACHE_SIZE) {
                continue;
            }
            self.add(measured.item(kind, path, &metadata, self.now));
        }
        Some(())
    }

    fn downloads(&mut self, downloads: &CheckedRoot) -> Option<()> {
        for (path, metadata) in children(&downloads.path, downloads.dev) {
            if self.cancel.load(Ordering::Relaxed) {
                return None;
            }
            if !is_finished_download(&path) {
                continue;
            }
            let measured = measure(&path, &metadata, &mut self.budget);
            // A folder not read to the end may hide a recent file.
            if measured.other_drive || measured.at_least {
                continue;
            }
            let newest = measured.newest.max(changed(&metadata));
            if self
                .now
                .duration_since(newest)
                .is_ok_and(|age| age >= OLD_DOWNLOAD_AGE)
            {
                self.add(measured.item(Kind::OldDownload, path, &metadata, self.now));
            }
        }
        Some(())
    }

    /// Runs last and on its own budget, so that a large home folder never costs the
    /// other groups their time.
    fn project_folders(&mut self, home: &CheckedRoot) -> Option<()> {
        let offered: HashSet<PathBuf> = self
            .report
            .items
            .iter()
            .map(|item| item.path.clone())
            .collect();
        let mut budget = Budget::new();
        for found in developer::find(home, &offered, &mut budget, self.cancel)? {
            if self.cancel.load(Ordering::Relaxed) {
                return None;
            }
            let measured = measure(&found.path, &found.metadata, &mut budget);
            // A folder not read to the end may hide another drive or a repository.
            let safe = !measured.other_drive && !measured.at_least && !measured.repository;
            if safe
                && measured.size >= MIN_CACHE_SIZE
                && developer::is_rebuildable(&found.path, self.cancel)
            {
                let item =
                    measured.item(Kind::ProjectFolder, found.path, &found.metadata, self.now);
                self.add(Item {
                    project: Some(found.project),
                    ..item
                });
            }
        }
        Some(())
    }

    fn add(&mut self, item: Item) {
        self.report.items.push(item);
        (self.progress)(self.report.items.len());
    }

    /// Largest first within each group, at most [`MAX_ITEMS`] per group.
    fn finish(mut self) -> Report {
        let items = &mut self.report.items;
        items.sort_by(|a, b| a.kind.cmp(&b.kind).then(b.size.cmp(&a.size)));
        let mut counts = std::collections::HashMap::new();
        items.retain(|item| {
            let count = counts.entry(item.kind).or_insert(0);
            *count += 1;
            *count <= MAX_ITEMS
        });
        self.report
    }
}

/// The chosen items that are still exactly as scanned, and whether any were dropped.
pub fn still_safe(items: &[Item], chosen: &[PathBuf]) -> (Vec<PathBuf>, bool) {
    let mut safe = Vec::new();
    let mut dropped = false;
    for path in chosen {
        match items.iter().find(|item| &item.path == path) {
            Some(item) if item.still_offered() => safe.push(path.clone()),
            _ => dropped = true,
        }
    }
    (safe, dropped)
}

struct CheckedRoot {
    path: PathBuf,
    dev: u64,
}

/// `root` if it is a real folder strictly inside `home`, owned by `owner`.
fn safe_root(root: &Path, home: &Path, owner: u32) -> Option<CheckedRoot> {
    let metadata = fs::symlink_metadata(root).ok()?;
    if !metadata.is_dir() || metadata.uid() != owner {
        return None;
    }
    let path = fs::canonicalize(root).ok()?;
    (path != home && path.starts_with(home)).then_some(CheckedRoot {
        path,
        dev: metadata.dev(),
    })
}

fn checked_home(home: &Path) -> Option<CheckedRoot> {
    let metadata = fs::symlink_metadata(home).ok()?;
    metadata.is_dir().then(|| CheckedRoot {
        path: home.to_path_buf(),
        dev: metadata.dev(),
    })
}

fn resolved(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The direct children of `folder` that are not links and sit on its drive.
fn children(folder: &Path, dev: u64) -> impl Iterator<Item = (PathBuf, fs::Metadata)> {
    fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(move |entry| {
            let path = entry.path();
            let metadata = fs::symlink_metadata(&path).ok()?;
            (!metadata.file_type().is_symlink() && metadata.dev() == dev)
                .then_some((path, metadata))
        })
}

fn is_finished_download(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return true;
    };
    !name.starts_with('.')
        && !PARTIAL_DOWNLOADS
            .iter()
            .any(|suffix| name.ends_with(suffix))
}

fn changed(metadata: &fs::Metadata) -> SystemTime {
    let modified = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);
    let status = u64::try_from(metadata.ctime())
        .map(|seconds| SystemTime::UNIX_EPOCH + Duration::from_secs(seconds))
        .unwrap_or(SystemTime::UNIX_EPOCH);
    modified.max(status)
}

struct Budget {
    ends: Instant,
    entries: usize,
}

impl Budget {
    fn new() -> Self {
        Self {
            ends: Instant::now() + TIME_BUDGET,
            entries: 0,
        }
    }

    fn spend(&mut self) -> bool {
        self.entries += 1;
        self.entries <= ENTRY_BUDGET
            && (!self.entries.is_multiple_of(256) || Instant::now() < self.ends)
    }
}

struct Measured {
    size: u64,
    newest: SystemTime,
    at_least: bool,
    /// Another drive is mounted somewhere inside; such an item is never offered.
    other_drive: bool,
    /// A Git repository is inside, which may hold work kept nowhere else.
    repository: bool,
}

impl Measured {
    fn item(self, kind: Kind, path: PathBuf, metadata: &fs::Metadata, now: SystemTime) -> Item {
        Item {
            kind,
            path,
            size: self.size,
            at_least: self.at_least,
            // A folder not read to the end may hide a recent change.
            in_use: self.at_least
                || now
                    .duration_since(self.newest)
                    .map_or(true, |age| age < IN_USE_WINDOW),
            changed: self.newest,
            project: None,
            identity: (metadata.dev(), metadata.ino()),
        }
    }
}

/// Space `path` takes and its newest change, without following links or
/// entering other drives.
fn measure(path: &Path, metadata: &fs::Metadata, budget: &mut Budget) -> Measured {
    let dev = metadata.dev();
    let mut measured = Measured {
        size: metadata.blocks() * 512,
        newest: changed(metadata),
        at_least: false,
        other_drive: false,
        repository: false,
    };
    let mut folders = if metadata.is_dir() {
        vec![path.to_path_buf()]
    } else {
        Vec::new()
    };
    while let Some(folder) = folders.pop() {
        let Ok(entries) = fs::read_dir(&folder) else {
            measured.at_least = true;
            continue;
        };
        for entry in entries.flatten() {
            if !budget.spend() {
                measured.at_least = true;
                return measured;
            }
            let Ok(inner) = entry.metadata() else {
                measured.at_least = true;
                continue;
            };
            if inner.dev() != dev {
                measured.other_drive = true;
                continue;
            }
            measured.repository |= entry.file_name() == ".git";
            measured.size += inner.blocks() * 512;
            measured.newest = measured.newest.max(changed(&inner));
            if inner.is_dir() {
                folders.push(entry.path());
            }
        }
    }
    measured
}

/// Whether a build or an install made `folder` and can make it again.
pub(super) fn is_build_folder(folder: &Path) -> bool {
    developer::is_certain(folder)
}

#[cfg(test)]
mod tests;
