// SPDX-License-Identifier: MIT

//! Which folders are backed up to which drive. A drive is known by its ID.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

const FOLDER: &str = "SFE Backup";
/// Holds the versions a backup replaced, in one folder for each backup.
pub const OLDER_VERSIONS: &str = "Older versions";

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct Backups {
    /// By [`drive_key`](super::drive_summary::drive_key).
    drives: BTreeMap<String, DriveBackup>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct DriveBackup {
    /// Tells computers that share a drive apart.
    computer: String,
    folders: Vec<Folder>,
    /// Seconds since 1970, of the last complete backup.
    pub finished: i64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Folder {
    source: String,
    /// Its name in the backup.
    name: String,
}

/// Whether the drive can be told from others when it is back.
pub fn is_recognizable(key: &str) -> bool {
    !key.starts_with("path:")
}

impl Backups {
    pub fn is_empty(&self) -> bool {
        self.drives.is_empty()
    }

    pub fn drive(&self, key: &str) -> Option<&DriveBackup> {
        self.drives.get(key)
    }

    /// Folders that were backed up before keep their place on the drive. No folders end the
    /// backup and leave what the drive has.
    pub fn set(&mut self, key: &str, computer: &str, sources: &[PathBuf]) {
        if sources.is_empty() {
            self.drives.remove(key);
            return;
        }
        let drive = self.drives.entry(key.to_owned()).or_default();
        if drive.computer.is_empty() {
            drive.computer = folder_name(computer);
        }
        drive.set_sources(sources);
    }

    pub fn note_finished(&mut self, key: &str, at: i64) {
        if let Some(drive) = self.drives.get_mut(key) {
            drive.finished = at;
        }
    }
}

impl DriveBackup {
    fn set_sources(&mut self, sources: &[PathBuf]) {
        let before = std::mem::take(&mut self.folders);
        for source in sources.iter().filter_map(|source| source.to_str()) {
            if self.folders.iter().any(|folder| folder.source == source) {
                continue;
            }
            let name = before
                .iter()
                .find(|folder| folder.source == source)
                .map_or_else(
                    || free_name(source, before.iter().chain(&self.folders)),
                    |folder| folder.name.clone(),
                );
            self.folders.push(Folder {
                source: source.to_owned(),
                name,
            });
        }
    }

    pub fn sources(&self) -> Vec<PathBuf> {
        let sources = self.folders.iter();
        sources.map(|folder| folder.source.clone().into()).collect()
    }

    /// The backed up folders with their names in the backup.
    pub fn folders(&self) -> Vec<(PathBuf, String)> {
        self.folders
            .iter()
            .map(|folder| (folder.source.clone().into(), folder.name.clone()))
            .collect()
    }

    pub fn root(&self, drive: &Path) -> PathBuf {
        drive.join(FOLDER).join(&self.computer)
    }
}

fn free_name<'a>(source: &str, taken: impl Iterator<Item = &'a Folder> + Clone) -> String {
    let name = Path::new(source).file_name().unwrap_or_default();
    let name = folder_name(&name.to_string_lossy());
    let is_free = |name: &str| {
        let name = name.to_lowercase();
        name != OLDER_VERSIONS.to_lowercase()
            && taken
                .clone()
                .all(|folder| folder.name.to_lowercase() != name)
    };
    if is_free(&name) {
        return name;
    }
    (2..)
        .map(|number| format!("{name} {number}"))
        .find(|name| is_free(name))
        .unwrap_or(name)
}

/// A name every drive can hold.
fn folder_name(name: &str) -> String {
    let name: String = name
        .chars()
        .map(|letter| {
            if letter.is_control() || r#"/\:*?"<>|"#.contains(letter) {
                '_'
            } else {
                letter
            }
        })
        .take(60)
        .collect();
    let name = name.trim().trim_matches('.').trim_end();
    if name.is_empty() {
        "Computer".to_owned()
    } else {
        name.to_owned()
    }
}

#[cfg(test)]
mod tests;
