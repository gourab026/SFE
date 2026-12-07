// SPDX-License-Identifier: MIT

//! Font files the user adds to SFE. They stay in SFE's own data folder rather than the
//! shared font folder, and are registered at the next start.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use skrifa::{MetadataProvider, raw::FileRef, string::StringId};
use strata_core::storage;

/// Largest font file accepted; a variable CJK family fits well within it.
pub const FONT_FILE_LIMIT: u64 = 32 * 1024 * 1024;
const FAMILY_NAME_LIMIT: usize = 128;
const EXTENSIONS: [&str; 3] = ["ttf", "otf", "ttc"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserFont {
    pub path: PathBuf,
    pub families: Vec<String>,
}

pub fn directory() -> PathBuf {
    glib::user_data_dir()
        .join(strata_core::product::DIR_NAME)
        .join("fonts")
}

/// The family names in a font file or collection, typographic names first. `None` when
/// any face fails to parse or has no usable name.
pub fn families(bytes: &[u8]) -> Option<Vec<String>> {
    let file = FileRef::new(bytes).ok()?;
    let mut names = Vec::new();
    for font in file.fonts() {
        let font = font.ok()?;
        let name = [StringId::TYPOGRAPHIC_FAMILY_NAME, StringId::FAMILY_NAME]
            .into_iter()
            .filter_map(|id| font.localized_strings(id).english_or_first())
            .map(|name| name.to_string().trim().to_owned())
            .find(|name| usable_name(name))?;
        if !names.contains(&name) {
            names.push(name);
        }
    }
    (!names.is_empty()).then_some(names)
}

fn usable_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= FAMILY_NAME_LIMIT && !name.chars().any(char::is_control)
}

fn extension(bytes: &[u8]) -> &'static str {
    match bytes.get(..4) {
        Some(b"ttcf") => "ttc",
        Some(b"OTTO") => "otf",
        _ => "ttf",
    }
}

/// Font files in `root`, sorted; links and other non-regular files are skipped.
pub fn installed(root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|entry| entry.path())
        .filter(|path| has_font_extension(path))
        .collect();
    paths.sort();
    paths
}

fn has_font_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str()))
}

/// Every installed font with its families; files that no longer parse are left out.
pub fn list(root: &Path) -> Vec<UserFont> {
    installed(root)
        .into_iter()
        .filter_map(|path| {
            let bytes = storage::read_untrusted(&path, FONT_FILE_LIMIT).ok()?;
            Some(UserFont {
                families: families(&bytes)?,
                path,
            })
        })
        .collect()
}

/// Copies a font file the user chose into `root`. The file must be a regular font file
/// within [`FONT_FILE_LIMIT`]; an identical font already there is returned as is, and an
/// existing file is never replaced. Fails with `InvalidData` when it is not a font.
pub fn import(root: &Path, source: &Path) -> io::Result<UserFont> {
    let bytes = storage::read_untrusted(source, FONT_FILE_LIMIT)?;
    let families = families(&bytes).ok_or(io::ErrorKind::InvalidData)?;
    if let Some(path) = installed(root)
        .into_iter()
        .find(|path| fs::read(path).is_ok_and(|existing| existing == bytes))
    {
        return Ok(UserFont { path, families });
    }
    fs::create_dir_all(root)?;
    let path = free_path(root, &file_stem(source), extension(&bytes));
    storage::atomic_write(&path, &bytes)?;
    Ok(UserFont { path, families })
}

fn file_stem(source: &Path) -> String {
    let stem: String = source
        .file_stem()
        .map(|stem| stem.to_string_lossy())
        .unwrap_or_default()
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '-' | '_') {
                character
            } else {
                '-'
            }
        })
        .take(64)
        .collect();
    let stem = stem.trim_matches('-');
    if stem.is_empty() {
        "font".to_owned()
    } else {
        stem.to_owned()
    }
}

fn free_path(root: &Path, stem: &str, extension: &str) -> PathBuf {
    let mut candidate = root.join(format!("{stem}.{extension}"));
    let mut number = 2;
    while candidate.symlink_metadata().is_ok() {
        candidate = root.join(format!("{stem}-{number}.{extension}"));
        number += 1;
    }
    candidate
}

/// Deletes a font SFE added. Only a font file directly inside `root` is removed.
pub fn remove(root: &Path, path: &Path) -> io::Result<()> {
    let inside = path.parent() == Some(root) && has_font_extension(path);
    if !inside {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    fs::remove_file(path)
}

#[cfg(test)]
mod tests;
