// SPDX-License-Identifier: MIT

//! Folders a tool fills by itself, which do not belong into commits.

use std::{
    fs, io,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

use strata_core::storage;

use super::{Change, ChangedFile, Changer, Denied};
use crate::services::cleanup;

const LIST: &str = ".gitignore";
/// Every one found is looked at on the disk.
const MOST: usize = 50;

impl Changer {
    /// Those of the new folders among `files` that a build or an install makes again.
    pub fn build_folders(&self, files: &[ChangedFile]) -> Vec<PathBuf> {
        let new = files.iter().filter(|file| {
            let is_folder = file.path.as_os_str().as_bytes().ends_with(b"/");
            is_folder && file.unticked == Some(Change::New)
        });
        // Without the slash at the end that marks a folder in the list.
        let folders = new
            .take(MOST)
            .map(|file| file.path.components().collect::<PathBuf>());
        folders
            .filter(|folder| cleanup::is_build_folder(&self.top().join(folder)))
            .collect()
    }

    /// Adds `folder` to the repository's list of what Git leaves alone.
    pub fn ignore(&self, folder: &Path) -> Result<(), Denied> {
        let pattern = pattern_for(folder).ok_or(Denied::Unreadable)?;
        let place = self.top().join(LIST);
        let failed = |error: io::Error| Denied::NotWritten(LIST.into(), error.kind());
        let mut list = match place.symlink_metadata() {
            Ok(found) if !found.is_file() => return Err(failed(io::ErrorKind::Other.into())),
            Ok(_) => fs::read(&place).map_err(failed)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(error) => return Err(failed(error)),
        };
        if !list.is_empty() && !list.ends_with(b"\n") {
            list.push(b'\n');
        }
        list.extend(pattern);
        list.push(b'\n');
        storage::atomic_write_config(&place, &list).map_err(failed)
    }
}

/// The line that means exactly this folder. `None` for a name no line can hold.
fn pattern_for(folder: &Path) -> Option<Vec<u8>> {
    let name = folder.as_os_str().as_bytes();
    if name.is_empty() || name.contains(&b'\n') || name.contains(&b'\r') {
        return None;
    }
    let mut pattern = vec![b'/'];
    for byte in name {
        if b"\\*?[ ".contains(byte) {
            pattern.push(b'\\');
        }
        pattern.push(*byte);
    }
    pattern.push(b'/');
    Some(pattern)
}
