// SPDX-License-Identifier: MIT

//! The files most recently changed in a project's folders.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant, SystemTime},
};

const MAX_DEPTH: usize = 8;
const MAX_ENTRIES: usize = 20_000;
const TIME_BUDGET: Duration = Duration::from_secs(2);
/// Folders tools fill on their own, where a change is not the user's.
pub(in crate::services) const GENERATED: [&str; 5] =
    ["node_modules", "target", "__pycache__", "venv", "build"];

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecentFile {
    pub path: PathBuf,
    pub modified: SystemTime,
}

/// The newest `limit` files under `roots`, newest first. Walks the folders
/// within a fixed budget, so it belongs off the interface thread.
pub fn recent_files(roots: &[PathBuf], limit: usize, cancel: &AtomicBool) -> Vec<RecentFile> {
    let deadline = Instant::now() + TIME_BUDGET;
    let mut seen = HashSet::new();
    let mut files = Vec::new();
    let mut visited = 0;
    for root in roots {
        for entry in walk(root).flatten() {
            visited += 1;
            let spent = visited > MAX_ENTRIES || Instant::now() > deadline;
            if spent || cancel.load(Ordering::Relaxed) {
                return newest(files, limit);
            }
            if !entry.file_type().is_some_and(|kind| kind.is_file()) {
                continue;
            }
            let Some(modified) = entry.metadata().ok().and_then(|data| data.modified().ok()) else {
                continue;
            };
            let path = entry.into_path();
            if seen.insert(path.clone()) {
                files.push(RecentFile { path, modified });
            }
        }
    }
    newest(files, limit)
}

fn walk(root: &Path) -> ignore::Walk {
    ignore::WalkBuilder::new(root)
        .max_depth(Some(MAX_DEPTH))
        .follow_links(false)
        .same_file_system(true)
        .parents(false)
        .filter_entry(|entry| {
            entry.depth() == 0
                || !entry.file_type().is_some_and(|kind| kind.is_dir())
                || !entry
                    .file_name()
                    .to_str()
                    .is_some_and(|name| GENERATED.contains(&name))
        })
        .build()
}

pub(super) fn newest(mut files: Vec<RecentFile>, limit: usize) -> Vec<RecentFile> {
    files.sort_by(|a, b| b.modified.cmp(&a.modified).then(a.path.cmp(&b.path)));
    files.truncate(limit);
    files
}
