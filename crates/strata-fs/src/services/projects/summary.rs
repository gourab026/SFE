// SPDX-License-Identifier: MIT

//! What a project's folders and files hold, by type.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::{self, Metadata},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant, SystemTime},
};

use super::{
    activity::is_kept,
    recent::{GENERATED, RecentFile, newest},
};
use crate::services::drive_summary::{Day, day_of};

const TIME_BUDGET: Duration = Duration::from_secs(15);
const LATELY: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const MAX_EXTENSION_CHARS: usize = 12;
/// How many files of each day are named.
pub const FILES_NAMED: usize = 40;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Summary {
    pub files: usize,
    pub folders: usize,
    pub bytes: u64,
    /// Files changed in the last seven days.
    pub changed_lately: usize,
    /// Files by the day of their last change, for the days [`super::Activity`] keeps.
    pub days: BTreeMap<Day, u64>,
    /// The latest [`FILES_NAMED`] files of each of these days, newest first. Never saved.
    pub files_by_day: BTreeMap<Day, Vec<RecentFile>>,
    /// The latest change to any file, in seconds since 1970.
    pub last_changed: Option<i64>,
    /// Largest first.
    pub types: Vec<TypeUse>,
    /// Git history and folders tools fill on their own, left out of the rest.
    pub generated_bytes: u64,
    /// Some of it could not be read, or there was too much to measure in time.
    pub partial: bool,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TypeUse {
    /// In lower case; empty for files without one.
    pub extension: String,
    pub files: usize,
    pub bytes: u64,
}

/// Measures `roots` without following links or entering other filesystems, counting
/// nested roots and files with several names once. `None` when `cancel` is set.
pub fn summarize(roots: &[PathBuf], cancel: &AtomicBool) -> Option<Summary> {
    summarize_within(roots, TIME_BUDGET, cancel)
}

pub(super) fn summarize_within(
    roots: &[PathBuf],
    budget: Duration,
    cancel: &AtomicBool,
) -> Option<Summary> {
    let mut walk = Walk {
        summary: Summary::default(),
        types: HashMap::new(),
        linked: HashSet::new(),
        pending: Vec::new(),
        since: SystemTime::now() - LATELY,
        today: day_at(SystemTime::now()),
        deadline: Instant::now() + budget,
        cancel,
    };
    for root in outermost(roots) {
        match fs::symlink_metadata(&root) {
            Ok(metadata) if metadata.is_dir() => walk.pending.push(Folder {
                path: root,
                device: metadata.dev(),
                generated: false,
            }),
            Ok(metadata) => walk.file(&root, &metadata, false),
            Err(_) => walk.summary.partial = true,
        }
    }
    walk.run()
}

/// The real paths of `roots`, without missing ones and those inside another.
fn outermost(roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut roots: Vec<_> = roots
        .iter()
        .filter_map(|root| root.canonicalize().ok())
        .collect();
    roots.sort();
    roots.dedup_by(|inner, outer| inner.starts_with(outer));
    roots
}

struct Folder {
    path: PathBuf,
    device: u64,
    generated: bool,
}

struct Walk<'a> {
    summary: Summary,
    types: HashMap<String, TypeUse>,
    linked: HashSet<(u64, u64)>,
    pending: Vec<Folder>,
    since: SystemTime,
    today: Option<Day>,
    deadline: Instant,
    cancel: &'a AtomicBool,
}

impl Walk<'_> {
    fn run(mut self) -> Option<Summary> {
        while let Some(folder) = self.pending.pop() {
            let Ok(entries) = fs::read_dir(&folder.path) else {
                self.summary.partial = true;
                continue;
            };
            for entry in entries {
                if self.cancel.load(Ordering::Relaxed) {
                    return None;
                }
                if Instant::now() >= self.deadline {
                    self.summary.partial = true;
                    return Some(self.finish());
                }
                match entry.and_then(|entry| Ok((entry.path(), entry.metadata()?))) {
                    Ok((path, metadata)) => self.entry(&folder, path, &metadata),
                    Err(_) => self.summary.partial = true,
                }
            }
        }
        Some(self.finish())
    }

    fn entry(&mut self, folder: &Folder, path: PathBuf, metadata: &Metadata) {
        if !metadata.is_dir() {
            self.file(&path, metadata, folder.generated);
            return;
        }
        if metadata.dev() != folder.device {
            return;
        }
        let generated = folder.generated || is_generated(&path);
        self.summary.folders += usize::from(!generated);
        self.pending.push(Folder {
            path,
            device: folder.device,
            generated,
        });
    }

    fn file(&mut self, path: &Path, metadata: &Metadata, generated: bool) {
        let another_name =
            metadata.nlink() > 1 && !self.linked.insert((metadata.dev(), metadata.ino()));
        if !metadata.is_file() || another_name {
            return;
        }
        // `st_blocks` counts units of 512 bytes on every filesystem.
        let bytes = metadata.blocks() * 512;
        if generated {
            self.summary.generated_bytes += bytes;
            return;
        }
        self.summary.files += 1;
        self.summary.bytes += bytes;
        if let Ok(modified) = metadata.modified() {
            self.changed(path, modified);
        }
        let extension = extension(path);
        let used = self
            .types
            .entry(extension.clone())
            .or_insert_with(|| TypeUse {
                extension,
                ..TypeUse::default()
            });
        used.files += 1;
        used.bytes += bytes;
    }

    fn changed(&mut self, path: &Path, at: SystemTime) {
        self.summary.changed_lately += usize::from(at >= self.since);
        // A date in the future says nothing about when the work was done.
        if let (Some(day), Some(today)) = (day_at(at), self.today)
            && day <= today
        {
            self.summary.last_changed = self.summary.last_changed.max(unix_seconds(at));
            if is_kept(day, today) {
                *self.summary.days.entry(day).or_default() += 1;
                self.name(day, path, at);
            }
        }
    }

    fn name(&mut self, day: Day, path: &Path, modified: SystemTime) {
        let files = self.summary.files_by_day.entry(day).or_default();
        files.push(RecentFile {
            path: path.to_path_buf(),
            modified,
        });
        // Thousands of files can carry the date they were copied on.
        if files.len() >= FILES_NAMED * 4 {
            *files = newest(std::mem::take(files), FILES_NAMED);
        }
    }

    fn finish(mut self) -> Summary {
        for files in self.summary.files_by_day.values_mut() {
            *files = newest(std::mem::take(files), FILES_NAMED);
        }
        let mut types: Vec<_> = self.types.into_values().collect();
        types.sort_by(|a, b| (b.bytes, &a.extension).cmp(&(a.bytes, &b.extension)));
        Summary {
            types,
            ..self.summary
        }
    }
}

/// The local calendar day of `at`.
fn day_at(at: SystemTime) -> Option<Day> {
    let local = glib::DateTime::from_unix_local(unix_seconds(at)?).ok()?;
    Some(day_of(&local))
}

fn unix_seconds(at: SystemTime) -> Option<i64> {
    let since = at.duration_since(SystemTime::UNIX_EPOCH).ok()?;
    i64::try_from(since.as_secs()).ok()
}

fn is_generated(folder: &Path) -> bool {
    folder
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name == ".git" || GENERATED.contains(&name))
}

/// Empty unless what follows the last dot looks like a file type.
fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|extension| extension.to_str())
        .filter(|extension| {
            extension.chars().count() <= MAX_EXTENSION_CHARS
                && extension.chars().all(char::is_alphanumeric)
        })
        .unwrap_or_default()
        .to_lowercase()
}

#[cfg(test)]
mod tests;
