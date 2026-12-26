// SPDX-License-Identifier: MIT

//! Search by meaning: vectors for file names and for the start of documents in
//! folders the user chose, so search can find files about what was typed. Off
//! until the user turns it on; turning it off deletes the stored vectors. Only
//! vectors are stored, never document text.

use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError},
};

pub use super::background_index::{BackgroundReader, Models, PassEnd, Progress, ReaderStatus};
use super::background_index::{Found, PrivateIndex};

mod file;
mod pass;
pub use pass::start_reader;

/// Shorter queries carry too little meaning to compare.
pub const MIN_QUERY_CHARS: usize = 3;
pub const MAX_RELATED: usize = 10;
/// Below this a file is not about the query. Set from the real model, where a
/// related phrase scores about 0.6 and unrelated text below 0.1.
pub const MIN_SIMILARITY: f32 = 0.35;
/// Pieces of a document's start that get a vector each.
pub const MAX_CHUNKS: usize = 3;
const MAX_INDEX_BYTES: u64 = 512 * 1024 * 1024;
/// Unsaved work that triggers a save: 500 names, or 10 documents.
const SAVE_AFTER: usize = 500;
const DOCUMENT_WEIGHT: usize = 50;
/// A save writes the whole index, so a larger one is saved less often.
const SAVE_SHARE: usize = 100;

/// Turns text into unit-length vectors. The main program installs one, so this
/// crate does not depend on a model runtime.
pub trait Embedder: Send + Sync {
    /// One vector per text, each cut to the model's window.
    fn embed(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>, String>;
    /// Up to `max_chunks` vectors for consecutive pieces of the start of `text`.
    fn embed_chunks(&self, text: &str, max_chunks: usize) -> Result<Vec<Vec<f32>>, String>;
    /// Names the model; vectors from another model start the index over.
    fn model_id(&self) -> &str;
}

static QUERY_EMBEDDER: OnceLock<Arc<dyn Embedder>> = OnceLock::new();

/// The embedder search uses for queries, on the search thread.
pub fn install_query_embedder(embedder: Arc<dyn Embedder>) {
    let _ = QUERY_EMBEDDER.set(embedder);
}

/// `None` when no embedder is installed or the model cannot run.
pub(crate) fn embed_query(query: &str) -> Option<Vec<f32>> {
    let embedder = QUERY_EMBEDDER.get()?;
    match embedder.embed(&[query]) {
        Ok(mut vectors) => vectors.pop(),
        Err(error) => {
            tracing::debug!(%error, "a search query could not be embedded");
            None
        }
    }
}

/// A unit vector kept as 8-bit integers with one scale.
#[derive(Clone, Debug, PartialEq)]
struct Vector {
    values: Box<[i8]>,
    scale: f32,
}

impl Vector {
    fn quantize(values: &[f32]) -> Self {
        let largest = values
            .iter()
            .fold(0.0_f32, |most, value| most.max(value.abs()));
        let scale = if largest > 0.0 { largest / 127.0 } else { 1.0 };
        let values = values
            .iter()
            .map(|value| (value / scale).round().clamp(-127.0, 127.0) as i8)
            .collect();
        Self { values, scale }
    }

    /// Cosine similarity with a unit-length `query` of the same length.
    fn similarity(&self, query: &[f32]) -> f32 {
        if self.values.len() != query.len() {
            return f32::MIN;
        }
        let dot: f32 = self
            .values
            .iter()
            .zip(query)
            .map(|(value, weight)| f32::from(*value) * weight)
            .sum();
        dot * self.scale
    }
}

struct Document {
    size: u64,
    modified: u64,
    vectors: Vec<Vector>,
}

/// Where names are read: the folders the search window covers.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct NameScope {
    pub roots: Vec<PathBuf>,
    pub exclusions: Vec<String>,
}

#[derive(Default)]
struct State {
    enabled: bool,
    loaded: bool,
    model: String,
    /// Keyed by `name_text`, so files that share a name share a vector.
    names: HashMap<String, Vector>,
    documents: HashMap<PathBuf, Document>,
    name_scope: NameScope,
    unsaved: usize,
}

/// Scores at or above `MIN_SIMILARITY` for one query.
#[derive(Debug, Default)]
pub struct Scores {
    /// Keyed by `name_text`.
    pub names: HashMap<String, f32>,
    /// Each document's best piece.
    pub documents: Vec<(PathBuf, f32)>,
}

impl Scores {
    pub fn is_empty(&self) -> bool {
        self.names.is_empty() && self.documents.is_empty()
    }
}

pub struct MeaningStore {
    index: PrivateIndex,
    state: Mutex<State>,
}

/// The store kept in the user's cache folder.
pub fn store() -> &'static MeaningStore {
    static STORE: OnceLock<MeaningStore> = OnceLock::new();
    STORE.get_or_init(|| MeaningStore {
        index: PrivateIndex::in_cache("meaning", "index.bin"),
        state: Mutex::new(State::default()),
    })
}

/// The text a file name is embedded as: separators become spaces, words in
/// `camelCase` are split, and case is folded.
pub fn name_text(name: &str) -> String {
    let mut text = String::with_capacity(name.len() + 4);
    let mut previous: Option<char> = None;
    for character in name.chars() {
        if matches!(
            character,
            '_' | '-' | '.' | ' ' | '+' | '(' | ')' | '[' | ']'
        ) {
            if !text.is_empty() && !text.ends_with(' ') {
                text.push(' ');
            }
        } else {
            if character.is_uppercase()
                && previous.is_some_and(char::is_lowercase)
                && !text.ends_with(' ')
            {
                text.push(' ');
            }
            text.extend(character.to_lowercase());
        }
        previous = Some(character);
    }
    text.trim_end().to_owned()
}

impl MeaningStore {
    /// `file` sits in a folder of its own, which is made owner-only.
    pub fn new(file: PathBuf) -> Self {
        Self {
            index: PrivateIndex::new(file),
            state: Mutex::new(State::default()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn is_enabled(&self) -> bool {
        self.lock().enabled
    }

    /// Names and documents with vectors.
    pub fn count(&self) -> usize {
        let state = self.lock();
        state.names.len() + state.documents.len()
    }

    /// Turns matching on, with the vectors an earlier session stored for `model`.
    pub fn enable(&self, model: &str) {
        let mut state = self.lock();
        state.enabled = true;
        if !state.loaded || state.model != model {
            let (names, documents) = file::load(&self.index, model, MAX_INDEX_BYTES);
            state.names = names;
            state.documents = documents;
            state.model = model.to_owned();
            state.loaded = true;
        }
    }

    /// Turns matching off and deletes the stored vectors, in memory and on disk.
    pub fn disable_and_clear(&self) -> io::Result<()> {
        let mut state = self.lock();
        let name_scope = std::mem::take(&mut state.name_scope);
        *state = State {
            name_scope,
            ..State::default()
        };
        self.index.delete()
    }

    pub fn try_lock_reading(&self) -> io::Result<Option<fs::File>> {
        self.index.try_lock_reading()
    }

    /// Where the next pass reads names.
    pub fn set_name_scope(&self, scope: NameScope) {
        self.lock().name_scope = scope;
    }

    fn name_scope(&self) -> NameScope {
        self.lock().name_scope.clone()
    }

    /// Forgets documents outside `folders` and saves at once.
    pub fn retain_folders(&self, folders: &[PathBuf]) -> io::Result<()> {
        let mut state = self.lock();
        if !state.enabled {
            return Ok(());
        }
        let before = state.documents.len();
        state
            .documents
            .retain(|path, _| folders.iter().any(|folder| path.starts_with(folder)));
        if state.documents.len() == before {
            return Ok(());
        }
        self.save(&mut state)
    }

    /// Names and documents whose meaning is close to the unit-length `query`.
    pub fn score(&self, query: &[f32]) -> Scores {
        let state = self.lock();
        if !state.enabled {
            return Scores::default();
        }
        let names = state
            .names
            .iter()
            .filter_map(|(name, vector)| {
                let score = vector.similarity(query);
                (score >= MIN_SIMILARITY).then(|| (name.clone(), score))
            })
            .collect();
        let documents = state
            .documents
            .iter()
            .filter_map(|(path, document)| {
                let best = document
                    .vectors
                    .iter()
                    .map(|vector| vector.similarity(query))
                    .fold(f32::MIN, f32::max);
                (best >= MIN_SIMILARITY).then(|| (path.clone(), best))
            })
            .collect();
        Scores { names, documents }
    }

    /// Forgets what is gone and lists what is new or changed; `None` when
    /// matching was turned off meanwhile.
    fn plan(
        &self,
        names: HashSet<String>,
        documents: Vec<Found>,
    ) -> Option<(Vec<String>, Vec<Found>)> {
        let mut state = self.lock();
        if !state.enabled {
            return None;
        }
        let before = (state.names.len(), state.documents.len());
        state.names.retain(|name, _| names.contains(name));
        let present: HashSet<&Path> = documents.iter().map(|found| found.path.as_path()).collect();
        state
            .documents
            .retain(|path, _| present.contains(path.as_path()));
        if (state.names.len(), state.documents.len()) != before {
            state.unsaved += 1;
        }
        let mut new_names: Vec<String> = names
            .into_iter()
            .filter(|name| !state.names.contains_key(name))
            .collect();
        new_names.sort();
        let changed = documents
            .into_iter()
            .filter(|found| {
                state.documents.get(&found.path).is_none_or(|stored| {
                    stored.size != found.size || stored.modified != found.modified
                })
            })
            .collect();
        Some((new_names, changed))
    }

    /// False when matching was turned off meanwhile: nothing is kept.
    fn record_names(&self, names: &[String], vectors: &[Vec<f32>]) -> bool {
        let mut state = self.lock();
        if !state.enabled {
            return false;
        }
        for (name, vector) in names.iter().zip(vectors) {
            state.names.insert(name.clone(), Vector::quantize(vector));
        }
        state.unsaved += names.len();
        self.save_when_due(&mut state);
        true
    }

    /// False when matching was turned off meanwhile: nothing is kept.
    fn record_document(&self, found: Found, vectors: &[Vec<f32>]) -> bool {
        let mut state = self.lock();
        if !state.enabled {
            return false;
        }
        let document = Document {
            size: found.size,
            modified: found.modified,
            vectors: vectors
                .iter()
                .map(|vector| Vector::quantize(vector))
                .collect(),
        };
        state.documents.insert(found.path, document);
        state.unsaved += DOCUMENT_WEIGHT;
        self.save_when_due(&mut state);
        true
    }

    fn save_when_due(&self, state: &mut State) {
        let held = state.names.len() + state.documents.len() * DOCUMENT_WEIGHT;
        self.save_every(state, SAVE_AFTER.max(held / SAVE_SHARE));
    }

    fn save_every(&self, state: &mut State, threshold: usize) {
        if state.unsaved >= threshold
            && let Err(error) = self.save(state)
        {
            tracing::warn!(%error, "unable to save the meaning index");
        }
    }

    fn save_pending(&self) {
        let mut state = self.lock();
        if state.enabled && state.unsaved > 0 {
            self.save_every(&mut state, 1);
        }
    }

    /// Runs under the lock, so turning matching off cannot race a write.
    fn save(&self, state: &mut State) -> io::Result<()> {
        let bytes = file::encode(&state.model, &state.names, &state.documents);
        self.index.write(&bytes)?;
        state.unsaved = 0;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
