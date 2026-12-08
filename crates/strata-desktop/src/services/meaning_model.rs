// SPDX-License-Identifier: MIT

//! The all-MiniLM-L6-v2 sentence model (sentence-transformers, Apache-2.0) for
//! search by meaning. SFE downloads it only when the user asks, from one pinned
//! revision, and checks each file's size and SHA-256.

use std::{
    cell::RefCell,
    io,
    panic::{self, AssertUnwindSafe},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, Mutex, OnceLock, PoisonError},
};

use rten::{Model, NodeId, RunOptions, ThreadPool};
use rten_tensor::{Layout, NdTensor};
use rten_text::{Tokenizer, tokenizer::EncodeOptions};
use strata_fs::services::meaning::Embedder;
use unicode_categories::UnicodeCategories;
use unicode_normalization::UnicodeNormalization;

pub use super::model_files::ModelFile;
use super::model_files::{self, are_installed, total_size};
pub use super::pinned_download::{DownloadCancel, DownloadError};

/// The model repository's revision. Files come from it, never from `main`.
pub const REVISION: &str = "1110a243fdf4706b3f48f1d95db1a4f5529b4d41";

/// The 8-bit export; the arm64 and avx512 files are the same bytes.
const MODEL: ModelFile = ModelFile {
    file: "model.onnx",
    url: "https://huggingface.co/sentence-transformers/all-MiniLM-L6-v2/resolve/1110a243fdf4706b3f48f1d95db1a4f5529b4d41/onnx/model_qint8_arm64.onnx",
    size: 23_026_053,
    sha256: "4278337fd0ff3c68bfb6291042cad8ab363e1d9fbc43dcb499fe91c871902474",
};

const TOKENIZER_FILE: ModelFile = ModelFile {
    file: "tokenizer.json",
    url: "https://huggingface.co/sentence-transformers/all-MiniLM-L6-v2/resolve/1110a243fdf4706b3f48f1d95db1a4f5529b4d41/tokenizer.json",
    size: 466_247,
    sha256: "be50c3628f2bf5bb5e3a7f17b1f74611b2561a3a27eeab05e5aa30f411572037",
};

pub const MODELS: [ModelFile; 2] = [MODEL, TOKENIZER_FILE];

/// The model's window, in tokens.
const MAX_TOKENS: usize = 256;
/// More than `MAX_CHUNKS` windows hold, so the tokenizer never sees a whole file.
const MAX_DOCUMENT_CHARS: usize = 8_000;

pub fn directory() -> PathBuf {
    glib::user_data_dir()
        .join(strata_core::product::DIR_NAME)
        .join("models")
        .join("minilm")
}

pub fn download_size() -> u64 {
    total_size(&MODELS)
}

pub fn is_installed(directory: &Path) -> bool {
    are_installed(directory, &MODELS)
}

/// Downloads the model into `directory`; `progress` receives bytes done and the
/// total. On any failure the files are removed again.
pub fn download(
    directory: &Path,
    cancel: &DownloadCancel,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<(), DownloadError> {
    model_files::download(directory, &MODELS, cancel, progress)
}

/// Deletes the model files and drops the loaded model.
pub fn remove(directory: &Path) -> io::Result<()> {
    *LOADED.lock().unwrap_or_else(PoisonError::into_inner) = None;
    model_files::remove(directory, &MODELS)
}

struct Loaded {
    model: Model,
    input_ids: NodeId,
    attention_mask: NodeId,
    token_type_ids: Option<NodeId>,
    output: NodeId,
}

/// One copy of the model for the whole process.
static LOADED: Mutex<Option<Arc<Loaded>>> = Mutex::new(None);

thread_local! {
    /// The tokenizer cannot be shared between threads; each thread that
    /// embeds keeps its own.
    static TOKENIZER: RefCell<Option<Rc<Tokenizer>>> = const { RefCell::new(None) };
}

/// Runs the model on a thread pool of its own with one thread, created on the
/// first call, so it runs at the priority of the thread that first used it.
pub struct SentenceEmbedder {
    directory: PathBuf,
    pool: OnceLock<Arc<ThreadPool>>,
}

impl SentenceEmbedder {
    pub fn new(directory: PathBuf) -> Self {
        Self {
            directory,
            pool: OnceLock::new(),
        }
    }

    fn loaded(&self) -> Result<Arc<Loaded>, String> {
        let mut slot = LOADED.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(loaded) = slot.as_ref() {
            return Ok(loaded.clone());
        }
        if !is_installed(&self.directory) {
            return Err("The meaning model is not installed.".to_owned());
        }
        let loaded = Arc::new(load(&self.directory)?);
        *slot = Some(loaded.clone());
        Ok(loaded)
    }

    fn pool(&self) -> Arc<ThreadPool> {
        self.pool
            .get_or_init(|| Arc::new(ThreadPool::with_num_threads(1)))
            .clone()
    }

    /// One unit vector per token sequence: the attention-masked mean of the
    /// last hidden state, normalized.
    fn vectors(&self, loaded: &Loaded, sequences: &[Vec<i32>]) -> Result<Vec<Vec<f32>>, String> {
        let rows = sequences.len();
        if rows == 0 {
            return Ok(Vec::new());
        }
        let columns = sequences.iter().map(Vec::len).max().unwrap_or(1).max(1);
        let mut ids = NdTensor::<i32, 2>::zeros([rows, columns]);
        let mut mask = NdTensor::<i32, 2>::zeros([rows, columns]);
        for (row, sequence) in sequences.iter().enumerate() {
            for (column, &id) in sequence.iter().enumerate() {
                ids[[row, column]] = id;
                mask[[row, column]] = 1;
            }
        }
        let mut inputs = vec![
            (loaded.input_ids, ids.into()),
            (loaded.attention_mask, mask.clone().into()),
        ];
        if let Some(types) = loaded.token_type_ids {
            inputs.push((types, NdTensor::<i32, 2>::zeros([rows, columns]).into()));
        }
        let mut options = RunOptions::default();
        options.thread_pool = Some(self.pool());
        let [hidden] = loaded
            .model
            .run_n(inputs, [loaded.output], Some(options))
            .map_err(|error| error.to_string())?;
        let hidden: NdTensor<f32, 3> = hidden
            .try_into()
            .map_err(|_| "The meaning model gave an unexpected output.".to_owned())?;
        Ok((0..rows).map(|row| pooled(&hidden, &mask, row)).collect())
    }

    fn tokenizer(&self) -> Result<Rc<Tokenizer>, String> {
        TOKENIZER.with(|slot| {
            if let Some(tokenizer) = slot.borrow().as_ref() {
                return Ok(tokenizer.clone());
            }
            let tokenizer = Rc::new(load_tokenizer(&self.directory)?);
            slot.replace(Some(tokenizer.clone()));
            Ok(tokenizer)
        })
    }
}

impl Embedder for SentenceEmbedder {
    fn embed(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>, String> {
        let loaded = self.loaded()?;
        let tokenizer = self.tokenizer()?;
        let sequences = texts
            .iter()
            .map(|text| {
                let text = model_text(text);
                guarded(|| {
                    let encoded = tokenizer
                        .encode(text.as_str(), Some(window()))
                        .map_err(|error| error.to_string())?;
                    ids(encoded.token_ids())
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        self.vectors(&loaded, &sequences)
    }

    fn embed_chunks(&self, text: &str, max_chunks: usize) -> Result<Vec<Vec<f32>>, String> {
        let loaded = self.loaded()?;
        let start = match text.char_indices().nth(MAX_DOCUMENT_CHARS) {
            Some((end, _)) => &text[..end],
            None => text,
        };
        let tokenizer = self.tokenizer()?;
        let text = model_text(start);
        let sequences = guarded(|| {
            tokenizer
                .encode_chunks(text.as_str().into(), window())
                .map_err(|error| error.to_string())?
                .iter()
                .take(max_chunks)
                .map(|chunk| ids(chunk.token_ids()))
                .collect::<Result<Vec<_>, _>>()
        })?;
        self.vectors(&loaded, &sequences)
    }

    fn model_id(&self) -> &str {
        REVISION
    }
}

/// The tokenizer without its normalizer: `model_text` does the same work,
/// because rten-text 0.28 panics mapping offsets back through its normalizer
/// for any word split into pieces.
fn load_tokenizer(directory: &Path) -> Result<Tokenizer, String> {
    let json = std::fs::read_to_string(directory.join(TOKENIZER_FILE.file))
        .map_err(|error| error.to_string())?;
    let mut config: serde_json::Value =
        serde_json::from_str(&json).map_err(|error| error.to_string())?;
    let normalizer = config
        .get_mut("normalizer")
        .ok_or_else(|| "The meaning tokenizer has no normalizer.".to_owned())?;
    *normalizer = serde_json::Value::Null;
    Tokenizer::from_json(&config.to_string()).map_err(|error| format!("{error:?}"))
}

fn load(directory: &Path) -> Result<Loaded, String> {
    let model = Model::load_file(directory.join(MODEL.file)).map_err(|error| error.to_string())?;
    let node = |name: &str| model.node_id(name).map_err(|error| error.to_string());
    let output = *model
        .output_ids()
        .first()
        .ok_or_else(|| "The meaning model has no output.".to_owned())?;
    Ok(Loaded {
        input_ids: node("input_ids")?,
        attention_mask: node("attention_mask")?,
        token_type_ids: model.node_id("token_type_ids").ok(),
        output,
        model,
    })
}

/// The text as the model's BERT normalizer leaves it: lowercase, with accents
/// and other combining marks removed.
fn model_text(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .nfd()
        .filter(|ch| !ch.is_mark_nonspacing())
        .collect()
}

/// Turns a panic in the tokenizer into an error, so a file the tokenizer
/// cannot handle never ends the reader or the search thread.
fn guarded<T>(work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    panic::catch_unwind(AssertUnwindSafe(work))
        .unwrap_or_else(|_| Err("The tokenizer could not read this text.".to_owned()))
}

fn window() -> EncodeOptions {
    EncodeOptions {
        max_chunk_len: Some(MAX_TOKENS),
        overlap: 0,
    }
}

fn ids(tokens: &[rten_text::TokenId]) -> Result<Vec<i32>, String> {
    tokens
        .iter()
        .map(|&id| i32::try_from(id).map_err(|_| "A token is out of range.".to_owned()))
        .collect()
}

fn pooled(hidden: &NdTensor<f32, 3>, mask: &NdTensor<i32, 2>, row: usize) -> Vec<f32> {
    let dimensions = hidden.size(2);
    let mut sum = vec![0.0_f32; dimensions];
    let mut count = 0.0_f32;
    for column in 0..hidden.size(1) {
        if mask[[row, column]] == 1 {
            count += 1.0;
            for (dimension, total) in sum.iter_mut().enumerate() {
                *total += hidden[[row, column, dimension]];
            }
        }
    }
    let mean: Vec<f32> = sum.iter().map(|total| total / count.max(1.0)).collect();
    let norm = mean.iter().map(|value| value * value).sum::<f32>().sqrt();
    if norm == 0.0 {
        return mean;
    }
    mean.iter().map(|value| value / norm).collect()
}

#[cfg(test)]
mod tests;
