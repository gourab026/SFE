// SPDX-License-Identifier: MIT

//! What a running paste writes down, so one cut off by a crash or a missing drive can be
//! continued. Each paste has a file of its own, locked for as long as it runs.

use std::{
    collections::HashSet,
    ffi::{OsStr, OsString},
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};

use serde::{Deserialize, Serialize};

use super::plain_name;
use crate::{
    model::hidden_names::{Leftover, classify},
    services::{TransferConflict, drive_summary::drive_key},
};

const VERSION: u32 = 1;
const EXTENSION: &str = "copy";
const LARGEST_RECORD: u64 = 64 << 20;

/// Smaller copies are done again sooner than anyone could answer a question about them.
const WORTH_BYTES: u64 = 64 << 20;
const WORTH_FILES: usize = 200;

pub(super) fn worth_recording(bytes: Option<u64>, files: usize) -> bool {
    #[cfg(any(test, feature = "test-support"))]
    if lock(&TEST_FOLDER).is_some() {
        return true;
    }
    bytes.is_none_or(|bytes| bytes >= WORTH_BYTES) || files >= WORTH_FILES
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(super) struct Header {
    version: u32,
    pub moving: bool,
    pub verify: bool,
    pub destination: PathBuf,
    /// Folders the paste uses, each with the drive it was on.
    drives: Vec<(PathBuf, String)>,
    pub items: Vec<RecordedItem>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(super) struct RecordedItem {
    pub source: PathBuf,
    /// The name it was to get at the destination.
    pub name: PathBuf,
    pub conflict: TransferConflict,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
enum Line {
    /// Each run of the paste, with the mount it wrote to.
    Run {
        mount: String,
        since: i64,
    },
    Started {
        item: usize,
    },
    Stage {
        item: usize,
        name: PathBuf,
    },
    Published {
        item: usize,
        name: PathBuf,
        whole: bool,
    },
}

/// Where and since when a run of a paste writes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Run {
    pub mount: String,
    pub since: i64,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct Progress {
    pub started: bool,
    /// Hidden folders beside the item, oldest first.
    pub stages: Vec<OsString>,
    pub published: Option<Placed>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Placed {
    pub name: OsString,
    /// Nothing of the item was left out because a drive went away.
    pub whole: bool,
}

impl Header {
    /// `None` where the record could not be read back or could not tell the drives again.
    pub(super) fn new(
        (moving, verify): (bool, bool),
        destination: PathBuf,
        items: Vec<RecordedItem>,
    ) -> Option<Self> {
        let mut folders = vec![destination.clone()];
        for item in &items {
            let folder = item.source.parent()?.to_path_buf();
            if !folders.contains(&folder) {
                folders.push(folder);
            }
        }
        let drives = folders
            .into_iter()
            .map(|folder| {
                let key = drive_key(&folder);
                tells_drives_apart(&key).then_some((folder, key))
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            version: VERSION,
            moving,
            verify,
            destination,
            drives,
            items,
        })
    }

    /// Whether every folder is there, on the drive it was on.
    pub(super) fn drives_present(&self) -> bool {
        self.drives
            .iter()
            .all(|(folder, key)| folder.is_dir() && drive_key(folder) == *key)
    }

    pub(super) fn destination_present(&self) -> bool {
        self.drives
            .first()
            .is_some_and(|(folder, key)| folder.is_dir() && drive_key(folder) == *key)
    }
}

/// A drive without an ID of its own is known only by its folder, which another can take.
fn tells_drives_apart(key: &str) -> bool {
    #[cfg(any(test, feature = "test-support"))]
    if lock(&TEST_FOLDER).is_some() {
        return true;
    }
    !key.starts_with("path:")
}

pub(super) struct Journal {
    path: PathBuf,
    file: Mutex<File>,
}

impl Journal {
    /// On the disk before the paste writes anything. `None` leaves the paste unrecorded.
    pub(super) fn begin(header: &Header, run: &Run) -> Option<Arc<Self>> {
        let folder = folder()?;
        Self::begin_in(&folder, header, run)
            .inspect_err(|error| tracing::warn!(%error, "could not write down a copy"))
            .ok()
            .map(Arc::new)
    }

    fn begin_in(folder: &Path, header: &Header, run: &Run) -> io::Result<Self> {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(folder)?;
        let name = format!("{}.{EXTENSION}", glib::uuid_string_random());
        let path = folder.join(name);
        let file = OpenOptions::new()
            .read(true)
            .append(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)?;
        let journal = Self {
            path,
            file: Mutex::new(file),
        };
        let started = journal.start(header, run);
        if started.is_err() {
            journal.remove();
        }
        started.map(|()| journal)
    }

    fn start(&self, header: &Header, run: &Run) -> io::Result<()> {
        let mut file = lock(&self.file);
        file.try_lock().map_err(io::Error::from)?;
        write_line(&mut file, header)?;
        write_line(&mut file, &Line::from(run))?;
        file.sync_all()?;
        if let Some(folder) = self.path.parent() {
            File::open(folder)?.sync_all()?;
        }
        Ok(())
    }

    /// A line that is lost only makes that item start again, or stay for the user to look at.
    fn note(&self, line: &Line) {
        if let Err(error) = write_line(&mut lock(&self.file), line) {
            tracing::warn!(%error, "could not write down a copy's progress");
        }
    }

    pub(super) fn run_again(&self, run: &Run) {
        self.note(&Line::from(run));
    }

    pub(super) fn started(&self, item: usize) {
        self.note(&Line::Started { item });
    }

    pub(super) fn staged(&self, item: usize, name: &OsStr) {
        self.note(&Line::Stage {
            item,
            name: name.into(),
        });
    }

    pub(super) fn published(&self, item: usize, placed: Placed) {
        self.note(&Line::Published {
            item,
            name: placed.name.into(),
            whole: placed.whole,
        });
    }

    pub(super) fn sync(&self) {
        if let Err(error) = lock(&self.file).sync_data() {
            tracing::warn!(%error, "could not write a copy's progress to the disk");
        }
    }

    pub(super) fn remove(&self) {
        if let Err(error) = fs::remove_file(&self.path)
            && error.kind() != io::ErrorKind::NotFound
        {
            tracing::warn!(%error, "could not remove a copy's record");
        }
    }
}

impl Drop for Journal {
    /// A program started at this moment holds the file open until it runs, and the lock with it.
    fn drop(&mut self) {
        let _ = lock(&self.file).unlock();
    }
}

impl From<&Run> for Line {
    fn from(run: &Run) -> Self {
        Self::Run {
            mount: run.mount.clone(),
            since: run.since,
        }
    }
}

fn write_line(file: &mut File, line: &impl Serialize) -> io::Result<()> {
    let mut text = serde_json::to_vec(line)?;
    text.push(b'\n');
    file.write_all(&text)
}

/// The record of a paste that no longer runs.
pub(super) struct Record {
    pub journal: Journal,
    pub header: Header,
    pub items: Vec<Progress>,
    pub runs: Vec<Run>,
}

impl Record {
    /// `None` while the paste still runs, here or in another SFE, or for what isn't a record.
    pub(super) fn open(path: &Path) -> Option<Self> {
        let mut file = OpenOptions::new()
            .read(true)
            .append(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(path)
            .ok()?;
        file.try_lock().ok()?;
        let mut bytes = Vec::new();
        (&mut file)
            .take(LARGEST_RECORD)
            .read_to_end(&mut bytes)
            .ok()?;
        let mut lines = bytes.split(|byte| *byte == b'\n');
        let header: Header = serde_json::from_slice(lines.next()?).ok()?;
        if header.version != VERSION || !header.items.iter().all(|item| plain(&item.name)) {
            return None;
        }
        let mut record = Self {
            items: vec![Progress::default(); header.items.len()],
            header,
            runs: Vec::new(),
            journal: Journal {
                path: path.to_path_buf(),
                file: Mutex::new(file),
            },
        };
        for line in lines.filter_map(|line| serde_json::from_slice(line).ok()) {
            record.follow(line);
        }
        if bytes.last() != Some(&b'\n') {
            lock(&record.journal.file).write_all(b"\n").ok()?;
        }
        Some(record)
    }

    fn follow(&mut self, line: Line) {
        match line {
            Line::Run { mount, since } => self.runs.push(Run { mount, since }),
            Line::Started { item } => {
                if let Some(item) = self.items.get_mut(item) {
                    item.started = true;
                }
            }
            Line::Stage { item, name } => {
                let name = name.into_os_string();
                if classify(&name) == Some(Leftover::IncompleteCopy)
                    && let Some(item) = self.items.get_mut(item)
                {
                    item.stages.push(name);
                }
            }
            Line::Published { item, name, whole } => {
                if plain(&name)
                    && let Some(item) = self.items.get_mut(item)
                {
                    item.published = Some(Placed {
                        name: name.into_os_string(),
                        whole,
                    });
                }
            }
        }
    }

    pub(super) fn path(&self) -> &Path {
        &self.journal.path
    }

    /// Since when `run`'s mount has been the only one written to: nothing of what was
    /// written can have been lost on the way to the drive then.
    pub(super) fn same_mount_since(&self, run: &Run) -> Option<i64> {
        self.runs
            .iter()
            .all(|earlier| earlier.mount == run.mount)
            .then(|| self.runs.iter().map(|earlier| earlier.since).min())
            .flatten()
    }
}

fn plain(name: &Path) -> bool {
    plain_name(name.as_os_str())
}

/// The pastes that were cut off. What another SFE still runs isn't among them.
pub(super) fn interrupted() -> Vec<Record> {
    let Some(entries) = folder().and_then(|folder| fs::read_dir(folder).ok()) else {
        return Vec::new();
    };
    let mut paths = entries
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension() == Some(OsStr::new(EXTENSION)))
        .collect::<Vec<_>>();
    paths.sort();
    paths.iter().filter_map(|path| Record::open(path)).collect()
}

/// Hidden folders in `folder` that a cut-off paste goes on with.
pub(super) fn claimed_stages(folder: &Path) -> HashSet<OsString> {
    interrupted()
        .into_iter()
        .filter(|record| record.header.destination == folder)
        .flat_map(|record| record.items)
        .flat_map(|item| item.stages)
        .collect()
}

/// A record by the path it was listed with, and by no other.
pub(super) fn open_listed(path: &Path) -> Option<Record> {
    (path.parent() == folder().as_deref()).then(|| Record::open(path))?
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(any(test, feature = "test-support"))]
static TEST_FOLDER: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Tests write no records unless they say where.
#[cfg(test)]
pub(super) fn set_folder_for_test(folder: Option<PathBuf>) {
    *lock(&TEST_FOLDER) = folder;
}

fn folder() -> Option<PathBuf> {
    #[cfg(any(test, feature = "test-support"))]
    {
        lock(&TEST_FOLDER).clone()
    }
    #[cfg(not(any(test, feature = "test-support")))]
    {
        Some(strata_core::storage::state_directory().join("copies"))
    }
}

#[cfg(test)]
mod tests;
