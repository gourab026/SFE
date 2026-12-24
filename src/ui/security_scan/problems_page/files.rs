// SPDX-License-Identifier: MIT

//! From a file the service names to one in the repository on this computer. Blocks.

use std::{
    path::{Component, Path, PathBuf},
    time::{Duration, UNIX_EPOCH},
};

/// `None` for a file that is gone or lies outside the repository, by its name or
/// through a link.
pub(super) fn find(top: &Path, file: &str) -> Option<PathBuf> {
    let relative = Path::new(file);
    let is_plain = relative
        .components()
        .all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
    if file.is_empty() || !is_plain {
        return None;
    }
    let path = top.join(relative);
    let target = path.canonicalize().ok()?;
    let inside = target.starts_with(top.canonicalize().ok()?) && target.is_file();
    inside.then_some(path)
}

/// Whether one of `files` was written after `time`, in seconds since 1970.
pub(super) fn changed_since(top: &Path, files: &[String], time: i64) -> bool {
    let time = UNIX_EPOCH + Duration::from_secs(time.try_into().unwrap_or_default());
    files
        .iter()
        .filter_map(|file| find(top, file)?.metadata().ok()?.modified().ok())
        .any(|modified| modified > time)
}

#[cfg(test)]
mod tests;
