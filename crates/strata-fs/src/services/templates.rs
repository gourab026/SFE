// SPDX-License-Identifier: MIT

//! The files in the desktop's Templates folder, which new files can start from.

use std::path::{Path, PathBuf};

#[cfg(test)]
mod tests;

/// Enough for any menu; a folder with more is not being used for templates.
const LIMIT: usize = 40;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Templates {
    /// The Templates folder, when the desktop has one of its own.
    pub folder: Option<PathBuf>,
    pub files: Vec<PathBuf>,
}

/// Where templates are kept. A desktop without the folder points it at home.
pub fn folder() -> Option<PathBuf> {
    glib::user_special_dir(glib::UserDirectory::Templates)
        .filter(|folder| *folder != glib::home_dir())
}

/// Reads `folder`; call it off the main thread.
pub fn read(folder: &Path) -> Templates {
    let Ok(entries) = folder.read_dir() else {
        return Templates::default();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| is_template(path))
        .collect();
    files.sort_by_key(|path| {
        path.file_name()
            .map(|name| name.to_string_lossy().to_lowercase())
    });
    files.truncate(LIMIT);
    Templates {
        folder: Some(folder.to_path_buf()),
        files,
    }
}

fn is_template(path: &Path) -> bool {
    let shown = path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| !name.starts_with('.') && !name.ends_with('~'));
    shown && path.is_file()
}
