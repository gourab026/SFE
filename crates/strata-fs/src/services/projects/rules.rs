// SPDX-License-Identifier: MIT

//! Folder rules: which files waiting in one folder belong in another.
//! A rule only lists files; moving them is an ordinary, undoable move.

use std::{
    collections::HashSet,
    ffi::OsString,
    io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use super::location_from_target;

/// Downloads still being written, under the names browsers give them.
const UNFINISHED: [&str; 5] = [
    ".part",
    ".crdownload",
    ".partial",
    ".download",
    ".opdownload",
];

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct Rule {
    pub from: String,
    pub to: String,
    /// Lowercase, without the leading dot. Empty means every type.
    pub extensions: Vec<String>,
    /// Text the file name must contain, in any letter case.
    pub name_contains: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WaitingFile {
    pub path: PathBuf,
    pub size: u64,
}

impl Rule {
    pub fn source(&self) -> Option<PathBuf> {
        local_path(&self.from)
    }

    pub fn destination(&self) -> Option<PathBuf> {
        local_path(&self.to)
    }

    pub fn takes(&self, name: &str) -> bool {
        let name = name.to_lowercase();
        let hidden = name.starts_with('.');
        let unfinished = UNFINISHED.iter().any(|suffix| name.ends_with(suffix));
        let typed = self.extensions.is_empty()
            || self
                .extensions
                .iter()
                .any(|extension| has_extension(&name, extension));
        !hidden && !unfinished && typed && name.contains(&self.name_contains.trim().to_lowercase())
    }

    /// The files the rule would move now, by name. Reads the folder, so it
    /// belongs off the interface thread.
    pub fn waiting(&self) -> io::Result<Vec<WaitingFile>> {
        let (Some(source), Some(destination)) = (self.source(), self.destination()) else {
            return Err(io::Error::from(io::ErrorKind::InvalidInput));
        };
        if source == destination {
            return Ok(Vec::new());
        }
        let mut names = HashSet::new();
        let mut files = Vec::new();
        for entry in std::fs::read_dir(&source)? {
            let entry = entry?;
            names.insert(entry.file_name());
            let taken = entry
                .file_name()
                .to_str()
                .is_some_and(|name| self.takes(name));
            if taken && entry.file_type().is_ok_and(|kind| kind.is_file()) {
                files.push(WaitingFile {
                    path: entry.path(),
                    size: entry.metadata().map_or(0, |metadata| metadata.len()),
                });
            }
        }
        files.retain(|file| !is_being_downloaded(&file.path, &names));
        files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(files)
    }
}

fn local_path(target: &str) -> Option<PathBuf> {
    location_from_target(target)?
        .native_path()
        .map(Path::to_path_buf)
}

fn has_extension(name: &str, extension: &str) -> bool {
    name.strip_suffix(extension)
        .and_then(|stem| stem.strip_suffix('.'))
        .is_some_and(|stem| !stem.is_empty())
}

/// Firefox keeps an empty `name.pdf` beside `name.pdf.part` while downloading.
fn is_being_downloaded(path: &Path, names: &HashSet<OsString>) -> bool {
    path.file_name().is_some_and(|name| {
        let mut partial = name.to_os_string();
        partial.push(".part");
        names.contains(&partial)
    })
}

/// Reads "pdf, .DOCX" as `pdf` and `docx`.
pub fn parse_extensions(text: &str) -> Vec<String> {
    let mut extensions: Vec<String> = Vec::new();
    for part in text.split([',', ';', ' ']) {
        let extension = part.trim().trim_start_matches(['*', '.']).to_lowercase();
        if !extension.is_empty() && !extension.contains('/') && !extensions.contains(&extension) {
            extensions.push(extension);
        }
    }
    extensions
}
