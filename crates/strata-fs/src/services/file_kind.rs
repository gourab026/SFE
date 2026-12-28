// SPDX-License-Identifier: MIT

//! What a file really is, told from its first bytes, and whether its name agrees.

use std::{
    collections::HashSet,
    ffi::OsStr,
    fs::{self, File},
    io::{self, Read},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

mod signatures;
#[cfg(test)]
mod tests;

use signatures::{DOCUMENT_ENDINGS, PROGRAM_ENDINGS};
pub use signatures::{Kind, kind_of_bytes};

const HEAD_BYTES: u64 = 4096;
pub const MAX_FOUND: usize = 500;
const PROGRESS_STEP: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    Missing,
    Wrong,
}

/// A file whose name and content disagree, and the name that would fit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mismatch {
    pub path: PathBuf,
    pub kind: &'static Kind,
    pub ending: Ending,
    pub fitting_name: String,
    /// Another file has the fitting name, or would get it too.
    pub taken: bool,
}

#[derive(Debug, Default)]
pub struct Report {
    pub found: Vec<Mismatch>,
    /// No other ending would fit these, so they are only named.
    pub disguised: Vec<(PathBuf, Disguise)>,
    /// More were found than [`MAX_FOUND`].
    pub truncated: bool,
    pub unreadable: usize,
}

/// Why a program could be taken for a document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disguise {
    /// Invisible characters turn part of the name around.
    TurnedName,
    /// `invoice.pdf.exe`
    DoubleEnding,
    /// A program inside a file named like a document.
    ProgramInside,
}

/// The type the first bytes give away. `None` when they match nothing known.
pub fn kind_of(path: &Path) -> io::Result<Option<&'static Kind>> {
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Ok(None);
    }
    Ok(kind_of_bytes(&head(file)?))
}

fn head(file: File) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    file.take(HEAD_BYTES).read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn ending(name: &str) -> Option<String> {
    let ending = Path::new(name).extension()?.to_str()?;
    Some(ending.to_ascii_lowercase())
}

/// Only an ending that belongs to another known type is called wrong; `.bak` or
/// `.dat` say nothing about the content.
pub fn mismatch(name: &str, kind: &'static Kind) -> Option<(Ending, String)> {
    let fitting = kind.endings.first()?;
    let Some(current) = ending(name) else {
        return Some((Ending::Missing, format!("{name}.{fitting}")));
    };
    if kind.endings.contains(&current.as_str()) || !signatures::is_known_ending(&current) {
        return None;
    }
    let stem = Path::new(name).file_stem()?.to_str()?;
    Some((Ending::Wrong, format!("{stem}.{fitting}")))
}

/// Whether opening this file would start something its name hides.
pub fn disguise(name: &str, kind: Option<&Kind>) -> Option<Disguise> {
    let last = ending(name);
    let program_inside = kind.is_some_and(|kind| kind.program);
    let named_program = last
        .as_deref()
        .is_some_and(|last| PROGRAM_ENDINGS.contains(&last));
    if !program_inside && !named_program {
        return None;
    }
    if name.chars().any(turns_text) {
        return Some(Disguise::TurnedName);
    }
    let is_document = |ending: &str| DOCUMENT_ENDINGS.contains(&ending);
    if program_inside && last.as_deref().is_some_and(is_document) {
        return Some(Disguise::ProgramInside);
    }
    let before = Path::new(name).file_stem().and_then(OsStr::to_str)?;
    let hidden = ending(before.trim_end())?;
    (named_program && is_document(&hidden)).then_some(Disguise::DoubleEnding)
}

/// [`disguise`] of the file at `path`, read only when its name calls for it.
pub fn disguise_of(path: &Path) -> Option<Disguise> {
    let name = path.file_name()?.to_str()?;
    let last = ending(name)?;
    let last = last.as_str();
    if !PROGRAM_ENDINGS.contains(&last) && !DOCUMENT_ENDINGS.contains(&last) {
        return None;
    }
    disguise(name, kind_of(path).ok().flatten())
}

pub fn without_hidden_marks(name: &str) -> String {
    name.chars().filter(|mark| !turns_text(*mark)).collect()
}

/// Direction overrides, embeddings and isolates. The plain marks that Arabic and
/// Hebrew names need are not among them.
fn turns_text(character: char) -> bool {
    matches!(character, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// Checks the files under `root` without following links, entering other drives or
/// looking at hidden items. `None` when `cancel` is set.
pub fn scan(root: &Path, cancel: &AtomicBool, progress: &mut dyn FnMut(usize)) -> Option<Report> {
    let mut report = Report::default();
    let Ok(device) = fs::metadata(root).map(|metadata| metadata.dev()) else {
        report.unreadable = 1;
        return Some(report);
    };
    let mut folders = vec![root.to_path_buf()];
    let mut checked = 0;
    while let Some(folder) = folders.pop() {
        let Ok(entries) = fs::read_dir(&folder) else {
            report.unreadable += 1;
            continue;
        };
        for entry in entries.flatten() {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            if entry.file_name().as_encoded_bytes().starts_with(b".") {
                continue;
            }
            let Ok(metadata) = entry.metadata() else {
                report.unreadable += 1;
                continue;
            };
            if metadata.is_dir() && metadata.dev() == device {
                folders.push(entry.path());
            } else if metadata.is_file() && metadata.len() > 0 {
                report.check(entry.path());
                checked += 1;
                if checked % PROGRESS_STEP == 0 {
                    progress(checked);
                }
            }
        }
    }
    report
        .found
        .sort_by(|left, right| left.path.cmp(&right.path));
    report
        .disguised
        .sort_by(|(left, _), (right, _)| left.cmp(right));
    report.truncated = report.found.len().max(report.disguised.len()) > MAX_FOUND;
    report.found.truncate(MAX_FOUND);
    report.disguised.truncate(MAX_FOUND);
    report.mark_taken();
    Some(report)
}

impl Report {
    fn mark_taken(&mut self) {
        let mut given = HashSet::new();
        for found in &mut self.found {
            let fitting = found.path.with_file_name(&found.fitting_name);
            found.taken = fitting.symlink_metadata().is_ok() || !given.insert(fitting);
        }
    }

    fn check(&mut self, path: PathBuf) {
        let kind = match kind_of(&path) {
            Ok(kind) => kind,
            Err(_) => {
                self.unreadable += 1;
                return;
            }
        };
        let Some(name) = path.file_name().and_then(OsStr::to_str) else {
            return;
        };
        if let Some(disguise) = disguise(name, kind) {
            self.disguised.push((path, disguise));
            return;
        }
        let Some(kind) = kind else {
            return;
        };
        if let Some((ending, fitting_name)) = mismatch(name, kind) {
            self.found.push(Mismatch {
                path,
                kind,
                ending,
                fitting_name,
                taken: false,
            });
        }
    }
}
