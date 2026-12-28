// SPDX-License-Identifier: MIT

//! Which names a folder held at the last visit, to notice new ones. Dates can't tell:
//! a copied file keeps its old one. Folders and names are kept scrambled.

use std::{collections::HashSet, ffi::OsStr, os::unix::ffi::OsStrExt, path::Path};

use ring::{digest, rand::SecureRandom};
use serde::{Deserialize, Serialize};

const MAX_FOLDERS: usize = 300;
/// A folder with more names is not remembered.
const MAX_NAMES: usize = 4_000;
const MAX_NAMES_IN_ALL: usize = 50_000;
/// A name takes this many characters.
const NAME_LENGTH: usize = 8;

/// Latest first.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct Visits {
    /// Random, so the stored values can't be looked up elsewhere.
    key: String,
    folders: Vec<Visit>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
struct Visit {
    folder: String,
    names: String,
}

/// The names a folder held.
#[derive(Clone, Debug, Default)]
pub struct Known {
    key: String,
    names: HashSet<u32>,
}

impl Known {
    pub fn has(&self, name: &OsStr) -> bool {
        self.names.contains(&name_value(&self.key, name))
    }
}

fn scramble(key: &str, bytes: &[u8]) -> [u8; 8] {
    let mut context = digest::Context::new(&digest::SHA256);
    context.update(key.as_bytes());
    context.update(bytes);
    let mut value = [0; 8];
    value.copy_from_slice(&context.finish().as_ref()[..8]);
    value
}

fn name_value(key: &str, name: &OsStr) -> u32 {
    let [first, second, third, fourth, ..] = scramble(key, name.as_bytes());
    u32::from_be_bytes([first, second, third, fourth])
}

fn folder_value(key: &str, folder: &Path) -> String {
    format!(
        "{:016x}",
        u64::from_be_bytes(scramble(key, folder.as_os_str().as_bytes()))
    )
}

fn new_key() -> Option<String> {
    let mut bytes = [0; 16];
    ring::rand::SystemRandom::new().fill(&mut bytes).ok()?;
    Some(format!("{:032x}", u128::from_be_bytes(bytes)))
}

impl Visits {
    /// `None` before the first visit, when nothing can be called new.
    pub fn known(&self, folder: &Path) -> Option<Known> {
        let folder = folder_value(&self.key, folder);
        let visit = self.folders.iter().find(|visit| visit.folder == folder)?;
        let names = (0..visit.names.len() / NAME_LENGTH)
            .filter_map(|index| {
                let start = index * NAME_LENGTH;
                u32::from_str_radix(visit.names.get(start..start + NAME_LENGTH)?, 16).ok()
            })
            .collect();
        Some(Known {
            key: self.key.clone(),
            names,
        })
    }

    /// Remembers what `folder` holds now. `false` when there is nothing to save.
    pub fn record<'a>(
        &mut self,
        folder: &Path,
        names: impl ExactSizeIterator<Item = &'a OsStr>,
    ) -> bool {
        if self.key.is_empty() {
            let Some(key) = new_key() else {
                return false;
            };
            self.key = key;
        }
        let value = folder_value(&self.key, folder);
        let before = self.folders.iter().position(|visit| visit.folder == value);
        let before = before.map(|index| (index, self.folders.remove(index)));
        if names.len() > MAX_NAMES {
            return before.is_some();
        }
        let mut names: Vec<u32> = names.map(|name| name_value(&self.key, name)).collect();
        names.sort_unstable();
        let visit = Visit {
            folder: value,
            names: names.iter().map(|name| format!("{name:08x}")).collect(),
        };
        let unchanged = before.is_some_and(|(index, before)| index == 0 && before == visit);
        self.folders.insert(0, visit);
        self.forget_oldest();
        !unchanged
    }

    fn forget_oldest(&mut self) {
        self.folders.truncate(MAX_FOLDERS);
        let mut names = 0;
        let fits = self.folders.iter().take_while(|visit| {
            names += visit.names.len() / NAME_LENGTH;
            names <= MAX_NAMES_IN_ALL
        });
        let fitting = fits.count();
        self.folders.truncate(fitting);
    }
}

#[cfg(test)]
mod tests;
