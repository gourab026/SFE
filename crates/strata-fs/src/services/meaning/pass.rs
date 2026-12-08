// SPDX-License-Identifier: MIT

//! One reading pass: names under the search roots, then documents in the
//! chosen folders. PDFs are read by the sandboxed helper; plain text files are
//! read here as bytes, which is no more parsing than a typed query gets.

use std::{
    collections::HashSet,
    fs, io,
    io::Read,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use strata_preview::sandbox::helper_text::{ReadFailure, read_pdf_text};

use super::{
    BackgroundReader, Embedder, MAX_CHUNKS, MeaningStore, Models, NameScope, PassEnd, Progress,
    ReaderStatus, name_text, store,
};
use crate::services::{
    background_index::{Found, IndexPass, Walk, find_files, has_extension, rest},
    search::SearchExclusions,
};

const MAX_NAMES: usize = 200_000;
const MAX_NAME_DEPTH: usize = 64;
const MAX_DOCUMENTS: usize = 20_000;
const MAX_DOCUMENT_DEPTH: usize = 16;
const MAX_DOCUMENT_BYTES: u64 = 50 * 1024 * 1024;
/// Enough of a document's start to tell what it is about.
const MAX_TEXT_BYTES: u64 = 64 * 1024;
const NAME_BATCH: usize = 64;
const PAUSE_BETWEEN_NAME_BATCHES: Duration = Duration::from_millis(50);
const PAUSE_BETWEEN_DOCUMENTS: Duration = Duration::from_millis(100);
/// Folders of generated files, skipped like the search window skips them.
const GENERATED_FOLDERS: [&str; 3] = ["node_modules", "target", "__pycache__"];
const PDF: [&str; 1] = ["pdf"];
const TEXT_EXTENSIONS: [&str; 36] = [
    "txt", "md", "markdown", "rst", "org", "tex", "csv", "tsv", "rtf", "html", "htm", "xml",
    "json", "yaml", "yml", "toml", "ini", "cfg", "rs", "py", "js", "ts", "go", "c", "h", "cpp",
    "hpp", "java", "kt", "swift", "rb", "php", "sh", "lua", "sql", "cs",
];

/// The reader that keeps the meaning index current. `embedder` runs on the
/// reader's thread, at its lowest priority.
pub fn start_reader(models: Models, embedder: Arc<dyn Embedder>) -> BackgroundReader {
    BackgroundReader::start(
        "sfe-meaning",
        MeaningPass {
            store: store(),
            models,
            embedder,
        },
    )
}

pub(super) struct MeaningPass {
    pub(super) store: &'static MeaningStore,
    pub(super) models: Models,
    pub(super) embedder: Arc<dyn Embedder>,
}

impl IndexPass for MeaningPass {
    fn enable(&self) {
        self.store.enable(self.embedder.model_id());
    }

    fn disable_and_clear(&self) -> io::Result<()> {
        self.store.disable_and_clear()
    }

    fn retain_folders(&self, folders: &[PathBuf]) -> io::Result<()> {
        self.store.retain_folders(folders)
    }

    fn try_lock_reading(&self) -> io::Result<Option<fs::File>> {
        self.store.try_lock_reading()
    }

    fn count(&self) -> usize {
        self.store.count()
    }

    fn ready(&self) -> Result<(), ReaderStatus> {
        if self.models.are_installed() {
            Ok(())
        } else {
            Err(ReaderStatus::NeedsModels)
        }
    }

    fn run(
        &self,
        folders: &[PathBuf],
        stop: &AtomicBool,
        progress: &mut dyn FnMut(Progress),
        stopped_because: &mut Option<ReaderStatus>,
    ) -> PassEnd {
        let names = collect_names(&self.store.name_scope(), stop);
        let documents = find_documents(folders, stop);
        if stop.load(Ordering::Relaxed) {
            return PassEnd::Stopped;
        }
        let Some((names, documents)) = self.store.plan(names, documents) else {
            return PassEnd::Stopped;
        };
        let total = names.len() + documents.len();
        let mut read = 0;
        progress(Progress { read, total });
        for batch in names.chunks(NAME_BATCH) {
            if let Some(end) = self.read_names(batch, stop, stopped_because) {
                return end;
            }
            read += batch.len();
            progress(Progress { read, total });
        }
        for document in documents {
            if let Some(end) = self.read_document(document, stop, stopped_because) {
                return end;
            }
            read += 1;
            progress(Progress { read, total });
        }
        self.store.save_pending();
        PassEnd::Finished
    }
}

impl MeaningPass {
    /// `Some` when the pass must end.
    fn read_names(
        &self,
        batch: &[String],
        stop: &AtomicBool,
        stopped_because: &mut Option<ReaderStatus>,
    ) -> Option<PassEnd> {
        if stop.load(Ordering::Relaxed) {
            return Some(self.stop_pass());
        }
        let texts: Vec<&str> = batch.iter().map(String::as_str).collect();
        let (names, vectors) = match self.embedder.embed(&texts) {
            Ok(vectors) => (batch.to_vec(), vectors),
            Err(error) => match self.embed_one_by_one(batch) {
                Some(found) => found,
                None => return Some(self.unavailable(error, stopped_because)),
            },
        };
        if !self.store.record_names(&names, &vectors) {
            return Some(PassEnd::Stopped);
        }
        rest(stop, PAUSE_BETWEEN_NAME_BATCHES);
        None
    }

    /// After a batch fails: the names the model can read, one at a time.
    /// `None` when it reads none of them, as when the model itself fails.
    fn embed_one_by_one(&self, batch: &[String]) -> Option<(Vec<String>, Vec<Vec<f32>>)> {
        let (names, vectors): (Vec<_>, Vec<_>) = batch
            .iter()
            .filter_map(|name| {
                let mut vector = self.embedder.embed(&[name.as_str()]).ok()?;
                Some((name.clone(), vector.pop()?))
            })
            .unzip();
        (!names.is_empty()).then_some((names, vectors))
    }

    /// `Some` when the pass must end.
    fn read_document(
        &self,
        document: Found,
        stop: &AtomicBool,
        stopped_because: &mut Option<ReaderStatus>,
    ) -> Option<PassEnd> {
        if stop.load(Ordering::Relaxed) {
            return Some(self.stop_pass());
        }
        let text = match document_text(&document.path, stop) {
            Ok(text) => text,
            Err(ReadFailure::Unreadable(detail)) => {
                tracing::debug!(%detail, "a document could not be read for search by meaning");
                String::new()
            }
            Err(ReadFailure::Cancelled) => return Some(self.stop_pass()),
            Err(ReadFailure::Unavailable(reason)) => {
                return Some(self.unavailable(reason, stopped_because));
            }
        };
        let vectors = if text.trim().is_empty() {
            Vec::new()
        } else {
            match self.embedder.embed_chunks(&text, MAX_CHUNKS) {
                Ok(vectors) => vectors,
                // Kept without vectors, so it is tried again only once it changes.
                Err(detail) => {
                    tracing::debug!(%detail, "a document could not be read for search by meaning");
                    Vec::new()
                }
            }
        };
        if !self.store.record_document(document, &vectors) {
            return Some(PassEnd::Stopped);
        }
        rest(stop, PAUSE_BETWEEN_DOCUMENTS);
        None
    }

    fn unavailable(&self, reason: String, stopped_because: &mut Option<ReaderStatus>) -> PassEnd {
        *stopped_because = Some(ReaderStatus::Unavailable(reason));
        self.stop_pass()
    }

    fn stop_pass(&self) -> PassEnd {
        self.store.save_pending();
        PassEnd::Stopped
    }
}

/// The distinct `name_text` of files and folders under the scope's roots,
/// without following links or entering hidden, excluded or generated folders.
pub(super) fn collect_names(scope: &NameScope, stop: &AtomicBool) -> HashSet<String> {
    let mut exclusions = scope.exclusions.clone();
    exclusions.extend(GENERATED_FOLDERS.map(str::to_owned));
    let exclusions = SearchExclusions::from_strings(&exclusions);
    let mut names = HashSet::new();
    let mut pending: Vec<(PathBuf, usize)> =
        scope.roots.iter().map(|root| (root.clone(), 0)).collect();
    while let Some((directory, depth)) = pending.pop() {
        if stop.load(Ordering::Relaxed) || names.len() >= MAX_NAMES {
            break;
        }
        let Ok(entries) = fs::read_dir(&directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let file_name = entry.file_name();
            let Some(name) = file_name.to_str() else {
                continue;
            };
            let path = entry.path();
            if name.starts_with('.')
                || kind.is_symlink()
                || exclusions.is_excluded(&path, name, kind.is_dir())
            {
                continue;
            }
            let text = name_text(name);
            if !text.is_empty() && names.len() < MAX_NAMES {
                names.insert(text);
            }
            if kind.is_dir() && depth < MAX_NAME_DEPTH {
                pending.push((path, depth + 1));
            }
        }
    }
    names
}

fn find_documents(folders: &[PathBuf], stop: &AtomicBool) -> Vec<Found> {
    let accept = |path: &Path, size: u64| {
        (has_extension(path, &TEXT_EXTENSIONS) || has_extension(path, &PDF))
            && (1..=MAX_DOCUMENT_BYTES).contains(&size)
    };
    let walk = Walk {
        accept: &accept,
        max_files: MAX_DOCUMENTS,
        max_depth: MAX_DOCUMENT_DEPTH,
    };
    find_files(folders, stop, &walk)
}

fn document_text(path: &Path, stop: &AtomicBool) -> Result<String, ReadFailure> {
    if has_extension(path, &PDF) {
        return read_pdf_text(path, stop);
    }
    read_plain_text(path).map_err(|error| ReadFailure::Unreadable(error.to_string()))
}

/// The start of a text file; a file with a NUL byte is not text.
pub(super) fn read_plain_text(path: &Path) -> io::Result<String> {
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .open(path)?;
    let mut bytes = Vec::new();
    file.take(MAX_TEXT_BYTES).read_to_end(&mut bytes)?;
    if bytes.contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "not a text file",
        ));
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}
