// SPDX-License-Identifier: MIT

//! Text read from pictures in folders the user chose, kept on this computer so
//! search can find a picture by the words in it. Off until the user turns it
//! on; turning it off deletes the stored text.

use std::{
    collections::{HashMap, HashSet},
    fs, io,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::{
        Mutex, MutexGuard, OnceLock, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::UNIX_EPOCH,
};

use serde::{Deserialize, Serialize};

use super::search::fold_for_search;

mod control;
pub use control::{Models, PictureTextReader, ReaderStatus};

/// Shorter queries match too much text to be useful.
pub const MIN_QUERY_CHARS: usize = 3;
pub const MAX_TEXT_MATCHES: usize = 20;
const PICTURE_EXTENSIONS: [&str; 6] = ["png", "jpg", "jpeg", "webp", "bmp", "gif"];
const MAX_PICTURE_BYTES: u64 = 20 * 1024 * 1024;
const MAX_PICTURES: usize = 50_000;
const MAX_DEPTH: usize = 16;
const MAX_INDEX_BYTES: u64 = 256 * 1024 * 1024;
const SAVE_EVERY: usize = 10;
const SNIPPET_CHARS: usize = 80;
const FORMAT_VERSION: u32 = 1;
const LOCK_NAME: &str = "reading.lock";

/// What reading one picture gave.
pub enum Reading {
    Text(String),
    /// This picture cannot be read; it is not tried again until it changes.
    Unreadable,
    /// No picture can be read now, so the pass ends.
    Stop,
}

#[derive(Debug, Eq, PartialEq)]
pub enum PassEnd {
    Finished,
    Stopped,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Progress {
    pub read: usize,
    pub total: usize,
}

#[derive(Deserialize, Serialize)]
struct StoredPicture {
    size: u64,
    modified: u64,
    text: String,
}

#[derive(Deserialize, Serialize)]
struct StoredIndex {
    version: u32,
    pictures: HashMap<String, StoredPicture>,
}

struct Picture {
    size: u64,
    modified: u64,
    text: String,
    /// `text` folded once, when read, so a keystroke only scans.
    folded: String,
}

impl Picture {
    fn new(size: u64, modified: u64, text: String) -> Self {
        let folded = fold_for_search(&text);
        Self {
            size,
            modified,
            text,
            folded,
        }
    }
}

#[derive(Default)]
struct State {
    enabled: bool,
    loaded: bool,
    pictures: HashMap<PathBuf, Picture>,
    unsaved: usize,
}

struct Found {
    path: PathBuf,
    size: u64,
    modified: u64,
}

pub struct PictureTextStore {
    file: PathBuf,
    state: Mutex<State>,
}

/// The store kept in the user's cache folder.
pub fn store() -> &'static PictureTextStore {
    static STORE: OnceLock<PictureTextStore> = OnceLock::new();
    STORE.get_or_init(|| {
        PictureTextStore::new(
            glib::user_cache_dir()
                .join(strata_core::product::DIR_NAME)
                .join("picture-text")
                .join("index.json"),
        )
    })
}

impl PictureTextStore {
    /// `file` sits in a folder of its own, which is made owner-only.
    pub fn new(file: PathBuf) -> Self {
        Self {
            file,
            state: Mutex::new(State::default()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn is_enabled(&self) -> bool {
        self.lock().enabled
    }

    pub fn picture_count(&self) -> usize {
        self.lock().pictures.len()
    }

    /// Turns matching on, with the text an earlier session stored.
    pub fn enable(&self) {
        let mut state = self.lock();
        state.enabled = true;
        if !state.loaded {
            state.pictures = load(&self.file);
            state.loaded = true;
        }
    }

    /// Turns matching off and deletes the stored text, in memory and on disk.
    pub fn disable_and_clear(&self) -> io::Result<()> {
        let mut state = self.lock();
        *state = State::default();
        let removed = match fs::remove_file(&self.file) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        };
        if let Some(folder) = self.file.parent() {
            let _ = fs::remove_file(folder.join(LOCK_NAME));
            let _ = fs::remove_dir(folder);
        }
        removed
    }

    /// Held while a pass runs, so a second SFE process does not read the same
    /// pictures. `None` while another process holds it.
    pub fn try_lock_reading(&self) -> io::Result<Option<fs::File>> {
        let lock = fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .mode(0o600)
            .open(self.private_folder()?.join(LOCK_NAME))?;
        match lock.try_lock() {
            Ok(()) => Ok(Some(lock)),
            Err(fs::TryLockError::WouldBlock) => Ok(None),
            Err(fs::TryLockError::Error(error)) => Err(error),
        }
    }

    /// The index's own folder, created owner-only and kept so.
    fn private_folder(&self) -> io::Result<&Path> {
        let folder = self
            .file
            .parent()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "index has no folder"))?;
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(folder)?;
        fs::set_permissions(folder, fs::Permissions::from_mode(0o700))?;
        Ok(folder)
    }

    /// Forgets the text of pictures outside `folders` and saves at once.
    pub fn retain_folders(&self, folders: &[PathBuf]) -> io::Result<()> {
        let mut state = self.lock();
        if !state.enabled {
            return Ok(());
        }
        let before = state.pictures.len();
        state
            .pictures
            .retain(|path, _| folders.iter().any(|folder| path.starts_with(folder)));
        if state.pictures.len() == before {
            return Ok(());
        }
        self.save(&mut state)
    }

    /// Up to `limit` pictures `admits` accepts whose text contains
    /// `folded_query`, a query folded with `fold_for_search`, each with the
    /// line that matched.
    pub fn search(
        &self,
        folded_query: &str,
        admits: impl Fn(&Path) -> bool,
        limit: usize,
    ) -> Vec<(PathBuf, String)> {
        let folded_query = folded_query.trim();
        if folded_query.chars().count() < MIN_QUERY_CHARS {
            return Vec::new();
        }
        let state = self.lock();
        if !state.enabled {
            return Vec::new();
        }
        let mut found: Vec<_> = state
            .pictures
            .iter()
            .filter(|(path, picture)| picture.folded.contains(folded_query) && admits(path))
            .map(|(path, picture)| (path.clone(), snippet(&picture.text, folded_query)))
            .collect();
        drop(state);
        found.sort_by(|left, right| left.0.cmp(&right.0));
        found.truncate(limit);
        found
    }

    /// Reads each picture in `folders` that is new or changed since it was
    /// last read, and forgets pictures that are gone. Checks `stop` between
    /// pictures.
    pub fn run_pass(
        &self,
        folders: &[PathBuf],
        stop: &AtomicBool,
        mut read: impl FnMut(&Path) -> Reading,
        mut progress: impl FnMut(Progress),
    ) -> PassEnd {
        let found = find_pictures(folders, stop);
        if stop.load(Ordering::Relaxed) {
            return PassEnd::Stopped;
        }
        let Some(pending) = self.forget_missing_and_list_changed(found) else {
            return PassEnd::Stopped;
        };
        let total = pending.len();
        progress(Progress { read: 0, total });
        for (done, picture) in pending.into_iter().enumerate() {
            if stop.load(Ordering::Relaxed) {
                return self.stop_pass();
            }
            let text = match read(&picture.path) {
                Reading::Text(text) => text,
                Reading::Unreadable => String::new(),
                Reading::Stop => return self.stop_pass(),
            };
            if !self.record(picture, text) {
                return PassEnd::Stopped;
            }
            progress(Progress {
                read: done + 1,
                total,
            });
        }
        self.save_pending();
        PassEnd::Finished
    }

    /// `None` when matching was turned off meanwhile.
    fn forget_missing_and_list_changed(&self, found: Vec<Found>) -> Option<Vec<Found>> {
        let mut state = self.lock();
        if !state.enabled {
            return None;
        }
        let present: HashSet<&Path> = found.iter().map(|picture| picture.path.as_path()).collect();
        let before = state.pictures.len();
        state
            .pictures
            .retain(|path, _| present.contains(path.as_path()));
        if state.pictures.len() != before {
            state.unsaved += 1;
        }
        let changed = |picture: &Found| {
            state.pictures.get(&picture.path).is_none_or(|stored| {
                stored.size != picture.size || stored.modified != picture.modified
            })
        };
        let pending = found.into_iter().filter(changed).collect();
        Some(pending)
    }

    /// False when matching was turned off while the picture was read: its text
    /// is not kept.
    fn record(&self, picture: Found, text: String) -> bool {
        let mut state = self.lock();
        if !state.enabled {
            return false;
        }
        let text = text.trim().to_owned();
        state.pictures.insert(
            picture.path,
            Picture::new(picture.size, picture.modified, text),
        );
        state.unsaved += 1;
        if state.unsaved >= SAVE_EVERY
            && let Err(error) = self.save(&mut state)
        {
            tracing::warn!(%error, "unable to save the text read from pictures");
        }
        true
    }

    fn stop_pass(&self) -> PassEnd {
        self.save_pending();
        PassEnd::Stopped
    }

    fn save_pending(&self) {
        let mut state = self.lock();
        if state.enabled
            && state.unsaved > 0
            && let Err(error) = self.save(&mut state)
        {
            tracing::warn!(%error, "unable to save the text read from pictures");
        }
    }

    /// Runs under the lock, so turning matching off cannot race a write.
    fn save(&self, state: &mut State) -> io::Result<()> {
        let stored = StoredIndex {
            version: FORMAT_VERSION,
            pictures: state
                .pictures
                .iter()
                .filter_map(|(path, picture)| {
                    let stored = StoredPicture {
                        size: picture.size,
                        modified: picture.modified,
                        text: picture.text.clone(),
                    };
                    Some((path.to_str()?.to_owned(), stored))
                })
                .collect(),
        };
        let bytes = serde_json::to_vec(&stored).map_err(io::Error::other)?;
        self.private_folder()?;
        strata_core::storage::atomic_write(&self.file, &bytes)?;
        state.unsaved = 0;
        Ok(())
    }
}

/// A missing, damaged or older file reads as empty, so reading starts over.
fn load(file: &Path) -> HashMap<PathBuf, Picture> {
    let Ok(bytes) = strata_core::storage::read_untrusted(file, MAX_INDEX_BYTES) else {
        return HashMap::new();
    };
    match serde_json::from_slice::<StoredIndex>(&bytes) {
        Ok(stored) if stored.version == FORMAT_VERSION => stored
            .pictures
            .into_iter()
            .map(|(path, stored)| {
                let picture = Picture::new(stored.size, stored.modified, stored.text);
                (PathBuf::from(path), picture)
            })
            .collect(),
        _ => HashMap::new(),
    }
}

/// Pictures in `folders`, without following links or entering hidden folders.
fn find_pictures(folders: &[PathBuf], stop: &AtomicBool) -> Vec<Found> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    for folder in folders {
        let mut pending = vec![(folder.clone(), 0)];
        while let Some((directory, depth)) = pending.pop() {
            if stop.load(Ordering::Relaxed) || found.len() >= MAX_PICTURES {
                return found;
            }
            let Ok(entries) = fs::read_dir(&directory) else {
                continue;
            };
            for entry in entries.flatten() {
                let name = entry.file_name();
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if name.as_encoded_bytes().starts_with(b".") {
                    continue;
                }
                let path = entry.path();
                if kind.is_dir() {
                    if depth < MAX_DEPTH {
                        pending.push((path, depth + 1));
                    }
                } else if kind.is_file()
                    && is_picture_name(&path)
                    && path.to_str().is_some()
                    && let Ok(metadata) = entry.metadata()
                    && (1..=MAX_PICTURE_BYTES).contains(&metadata.len())
                    && seen.insert(path.clone())
                {
                    found.push(Found {
                        path,
                        size: metadata.len(),
                        modified: modified_nanos(&metadata),
                    });
                }
            }
        }
    }
    found
}

fn is_picture_name(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            PICTURE_EXTENSIONS
                .iter()
                .any(|known| extension.eq_ignore_ascii_case(known))
        })
}

fn modified_nanos(metadata: &fs::Metadata) -> u64 {
    metadata
        .modified()
        .ok()
        .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| {
            u64::try_from(since.as_nanos()).unwrap_or(u64::MAX)
        })
}

/// The first line that matches, cut to about `SNIPPET_CHARS` around the match.
fn snippet(text: &str, folded_query: &str) -> String {
    let line = text
        .lines()
        .find(|line| fold_for_search(line).contains(folded_query))
        .or_else(|| text.lines().next())
        .unwrap_or_default()
        .trim();
    let characters: Vec<char> = line.chars().collect();
    if characters.len() <= SNIPPET_CHARS {
        return line.to_owned();
    }
    let folded = fold_for_search(line);
    // Folding rarely changes a line's length, so the position carries over.
    let at = folded
        .find(folded_query)
        .map_or(0, |byte| folded[..byte].chars().count());
    let start = at
        .saturating_sub(SNIPPET_CHARS / 3)
        .min(characters.len() - SNIPPET_CHARS);
    let end = start + SNIPPET_CHARS;
    let mut cut = String::new();
    if start > 0 {
        cut.push('…');
    }
    cut.extend(&characters[start..end]);
    if end < characters.len() {
        cut.push('…');
    }
    cut
}

#[cfg(test)]
mod tests;
