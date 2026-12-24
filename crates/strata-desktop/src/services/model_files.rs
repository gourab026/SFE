// SPDX-License-Identifier: MIT

//! Model files SFE downloads only when the user asks, each pinned by URL, size
//! and SHA-256 like downloaded fonts, into a folder of their own.

use std::{fs, io, path::Path};

use super::pinned_download::{self, DownloadCancel, DownloadError, Pin};

pub struct ModelFile {
    pub file: &'static str,
    pub url: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

pub fn total_size(models: &[ModelFile]) -> u64 {
    models.iter().map(|model| model.size).sum()
}

/// Whether every file is present at its pinned size.
pub fn are_installed(directory: &Path, models: &[ModelFile]) -> bool {
    models
        .iter()
        .all(|model| pinned_download::is_present(&directory.join(model.file), model.size))
}

/// Downloads every file into `directory`; `progress` receives bytes done and
/// the total. On any failure the files are removed again.
pub fn download(
    directory: &Path,
    models: &[ModelFile],
    cancel: &DownloadCancel,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<(), DownloadError> {
    fs::create_dir_all(directory)?;
    let files: Vec<_> = models
        .iter()
        .map(|model| {
            let pin = Pin {
                url: model.url,
                size: model.size,
                sha256: model.sha256,
            };
            (pin, directory.join(model.file))
        })
        .collect();
    pinned_download::fetch_all(&files, cancel, progress, &|_| Ok(()))
}

/// Deletes the files; files already gone are fine.
pub fn remove(directory: &Path, models: &[ModelFile]) -> io::Result<()> {
    pinned_download::remove_files(models.iter().map(|model| directory.join(model.file)))
}
