// SPDX-License-Identifier: MIT

//! Compares folders with their backup on a drive, and copies what the backup lacks.
//!
//! A file is copied under a name in [`UNFINISHED`] and gets its own once the drive has stored
//! it, so a drive that is unplugged never holds half a file under a real name.

use std::{
    collections::HashSet,
    ffi::OsStr,
    fs::{self, File, Metadata},
    io,
    os::{
        fd::AsFd,
        unix::fs::{DirBuilderExt, MetadataExt},
    },
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use gio::prelude::*;
use rustix::{
    fs::{AtFlags, CWD, RenameFlags, Timestamps},
    io::Errno,
};

use super::{
    copy_engine::{self, Destination, Options},
    fs_ops::fs as fs_ops,
    mount_profile::name_rules,
    names::{Taken, fix::fix_name},
    progress::TransferProgressTracker,
    release::ActiveOperation,
};
use crate::{
    adapters::volume::{MountTable, NameProfile},
    services::{
        OperationEvent, OperationRequestId, backup::OLDER_VERSIONS, folder_compare::same_bytes,
        gio_error_detail,
    },
};

#[cfg(test)]
mod tests;

const UNFINISHED: &str = ".unfinished";
const BATCH_FILES: usize = 100;
const BATCH_BYTES: u64 = 256 * 1024 * 1024;
/// FAT stores times in steps of two seconds.
const ROUGH_SECONDS: u64 = 2;

#[derive(Clone, Debug)]
pub struct BackupTask {
    root: PathBuf,
    folders: Vec<(PathBuf, String)>,
    drive: PathBuf,
    device: u64,
}

impl BackupTask {
    /// For the drive that is at `drive` now. `folders` have their names in `root`.
    pub fn on(drive: &Path, root: PathBuf, folders: Vec<(PathBuf, String)>) -> io::Result<Self> {
        Ok(Self {
            root,
            folders,
            drive: drive.to_path_buf(),
            device: fs::metadata(drive)?.dev(),
        })
    }

    /// Once the drive is gone, its folder may be an ordinary one on another drive.
    fn is_there(&self) -> bool {
        fs::metadata(&self.drive).is_ok_and(|found| found.dev() == self.device)
    }

    fn unfinished(&self) -> PathBuf {
        self.root.join(UNFINISHED)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct Change {
    source: PathBuf,
    target: PathBuf,
    bytes: u64,
    /// The backup has another version, or something else of that name.
    replaces: bool,
}

#[derive(Debug, Default)]
pub struct Changes {
    /// Parents come first.
    folders: Vec<Change>,
    files: Vec<Change>,
    /// The same contents under another date, which would be read again every time.
    dated: Vec<(PathBuf, PathBuf)>,
    /// Files and folders that can't be read or have no name of their own on the drive.
    pub left_out: usize,
}

impl Changes {
    pub fn new_files(&self) -> usize {
        self.files.len() - self.changed_files()
    }

    pub fn changed_files(&self) -> usize {
        self.files.iter().filter(|change| change.replaces).count()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    pub fn bytes(&self) -> u64 {
        self.files.iter().map(|change| change.bytes).sum()
    }
}

/// `Ok(None)` when `cancel` is set. Nothing is written.
pub fn compare(task: &BackupTask, cancel: &AtomicBool) -> io::Result<Option<Changes>> {
    if !task.is_there() {
        return Err(io::ErrorKind::NotFound.into());
    }
    let mounts = MountTable::current();
    let limited = mounts.fs_type_for(&task.drive).is_some_and(|kind| {
        matches!(
            kind,
            "vfat" | "msdos" | "exfat" | "fuseblk" | "ntfs" | "ntfs3"
        )
    });
    let drive = File::open(&task.drive)?;
    let mut comparison = Comparison {
        names: name_rules(fs_ops(), drive.as_fd()),
        mounts,
        limited,
        left_out: [glib::user_cache_dir(), glib::user_data_dir().join("Trash")],
        cancel,
        changes: Changes::default(),
    };
    for (source, name) in &task.folders {
        let target = task.root.join(name);
        // A drive that isn't there now looks like an empty folder or none.
        let Ok(metadata) = fs::metadata(source) else {
            comparison.changes.left_out += 1;
            continue;
        };
        let there = comparison.folder_there(source, &target, &metadata)?;
        if comparison.folder(source, &target, there).is_none() {
            return Ok(None);
        }
    }
    Ok(Some(comparison.changes))
}

struct Comparison<'a> {
    names: NameProfile,
    mounts: MountTable,
    /// The drive has no links, rough dates, and doesn't tell "a" from "A".
    limited: bool,
    left_out: [PathBuf; 2],
    cancel: &'a AtomicBool,
    changes: Changes,
}

fn found(path: &Path) -> io::Result<Option<Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(Some(metadata)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

impl Comparison<'_> {
    /// `None` when cancelled.
    fn folder(&mut self, source: &Path, target: &Path, there: bool) -> Option<()> {
        let mut entries: Vec<_> = match fs::read_dir(source) {
            Ok(listing) => listing.collect(),
            Err(_) => {
                self.changes.left_out += 1;
                return Some(());
            }
        };
        entries.sort_by_key(|entry| entry.as_ref().ok().map(fs::DirEntry::file_name));
        let mut taken = HashSet::new();
        for entry in entries {
            if self.cancel.load(Ordering::Relaxed) {
                return None;
            }
            let entry = entry.and_then(|entry| Ok((entry.file_name(), entry.metadata()?)));
            let Ok((name, metadata)) = entry else {
                self.changes.left_out += 1;
                continue;
            };
            let path = source.join(&name);
            if !self.is_backed_up(&path, &metadata) {
                continue;
            }
            let stored = fix_name(&name, &self.names, metadata.is_dir()).name;
            if self.limited && !taken.insert(stored.to_string_lossy().to_lowercase()) {
                self.changes.left_out += 1;
                continue;
            }
            let target = target.join(&*stored);
            if metadata.is_dir() {
                match self.folder_there(&path, &target, &metadata) {
                    Ok(there) => self.folder(&path, &target, there)?,
                    Err(_) => self.changes.left_out += 1,
                }
            } else {
                self.file(path, target, (&metadata, there))?;
            }
        }
        Some(())
    }

    fn is_backed_up(&self, path: &Path, metadata: &Metadata) -> bool {
        if metadata.is_dir() {
            return !self.left_out.iter().any(|left_out| left_out == path)
                && self
                    .mounts
                    .mount_at(path)
                    .is_none_or(|(_, site)| site.point != path);
        }
        metadata.is_file() || metadata.is_symlink() && !self.limited
    }

    /// Whether the backup has the folder; one it lacks is noted.
    fn folder_there(
        &mut self,
        source: &Path,
        target: &Path,
        metadata: &Metadata,
    ) -> io::Result<bool> {
        if !metadata.is_dir() {
            return Err(io::ErrorKind::NotADirectory.into());
        }
        let existing = found(target)?;
        let there = existing.as_ref().is_some_and(Metadata::is_dir);
        if !there {
            self.changes.folders.push(Change {
                source: source.to_path_buf(),
                target: target.to_path_buf(),
                bytes: 0,
                replaces: existing.is_some(),
            });
        }
        Ok(there)
    }

    fn file(
        &mut self,
        source: PathBuf,
        target: PathBuf,
        (metadata, may_exist): (&Metadata, bool),
    ) -> Option<()> {
        let existing = if may_exist { found(&target) } else { Ok(None) };
        let same = match &existing {
            Ok(None) => Ok(Some(false)),
            Ok(Some(existing)) => self.is_same((&source, metadata), (&target, existing)),
            Err(_) => {
                self.changes.left_out += 1;
                return Some(());
            }
        };
        match same {
            Ok(Some(true)) => {}
            Ok(Some(false)) => self.changes.files.push(Change {
                source,
                target,
                bytes: metadata.len(),
                replaces: matches!(existing, Ok(Some(_))),
            }),
            Ok(None) => return None,
            Err(_) => self.changes.left_out += 1,
        }
        Some(())
    }

    fn is_same(
        &mut self,
        (source, new): (&Path, &Metadata),
        (target, old): (&Path, &Metadata),
    ) -> io::Result<Option<bool>> {
        if new.file_type() != old.file_type() {
            return Ok(Some(false));
        }
        if new.is_symlink() {
            return Ok(Some(fs::read_link(source)? == fs::read_link(target)?));
        }
        if new.len() != old.len() {
            return Ok(Some(false));
        }
        let same_time = if self.limited {
            new.mtime().abs_diff(old.mtime()) <= ROUGH_SECONDS
        } else {
            (new.mtime(), new.mtime_nsec()) == (old.mtime(), old.mtime_nsec())
        };
        if same_time {
            return Ok(Some(true));
        }
        let same = same_bytes(File::open(source)?, File::open(target)?, self.cancel)?;
        if same == Some(true) {
            self.changes
                .dated
                .push((source.to_path_buf(), target.to_path_buf()));
        }
        Ok(same)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Progress {
    pub files: usize,
    pub total_files: usize,
    pub bytes: u64,
    pub total_bytes: u64,
    pub name: String,
}

#[derive(Debug, Default)]
pub struct Outcome {
    pub copied: usize,
    pub failed: Vec<(PathBuf, String)>,
    /// Why the backup ended before its end.
    pub stopped: Option<String>,
    pub cancelled: bool,
}

/// Replaced versions go into `Older versions/<dated>`; nothing on the drive is deleted.
pub async fn run(
    task: BackupTask,
    changes: Changes,
    dated: String,
    progress: Rc<dyn Fn(Progress)>,
    cancellable: gio::Cancellable,
) -> Outcome {
    let _operation = ActiveOperation::begin([task.root.clone()]);
    let mut outcome = Outcome::default();
    let tracker = tracker(&changes, progress);
    let Changes {
        folders,
        files,
        dated: other_dates,
        ..
    } = changes;
    let older = task.root.join(OLDER_VERSIONS).join(dated);
    let begun = {
        let (task, older) = (task.clone(), older.clone());
        in_background(move || Backup::begin(task, older, &folders)).await
    };
    let backup = match begun {
        Ok((backup, failed)) => {
            outcome.failed = failed;
            Arc::new(backup)
        }
        Err(error) => {
            outcome.stopped = Some(error.to_string());
            return outcome;
        }
    };
    copy_files(&backup, files, (&tracker, &cancellable), &mut outcome).await;
    outcome.cancelled = cancellable.is_cancelled();
    let ended = in_background(move || backup.end(&other_dates)).await;
    if let (Err(error), None) = (ended, &outcome.stopped) {
        outcome.stopped = Some(error.to_string());
    }
    outcome
}

fn tracker(changes: &Changes, progress: Rc<dyn Fn(Progress)>) -> Rc<TransferProgressTracker> {
    let (total_bytes, total_files) = (changes.bytes(), changes.files.len());
    TransferProgressTracker::new(
        OperationRequestId(0),
        Some(total_bytes),
        Some(total_files),
        Rc::new(move |event| {
            if let OperationEvent::TransferProgress {
                completed_files,
                current_file,
                transferred_bytes,
                ..
            } = event
            {
                progress(Progress {
                    files: completed_files.min(total_files),
                    total_files,
                    bytes: transferred_bytes.min(total_bytes),
                    total_bytes,
                    name: current_file.unwrap_or_default(),
                });
            }
        }),
    )
}

async fn in_background<T: Send + 'static>(
    work: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> io::Result<T> {
    gio::spawn_blocking(work)
        .await
        .unwrap_or_else(|_| Err(io::Error::other("the backup stopped unexpectedly")))
}

async fn copy_files(
    backup: &Arc<Backup>,
    files: Vec<Change>,
    (tracker, cancellable): (&Rc<TransferProgressTracker>, &gio::Cancellable),
    outcome: &mut Outcome,
) {
    let mut batch = Batch::default();
    for change in files {
        if cancellable.is_cancelled() {
            break;
        }
        let stage = backup.task.unfinished().join(batch.next.to_string());
        batch.next += 1;
        let copied = copy_engine::copy_local(
            change.source.clone(),
            Destination::New(stage.clone(), Taken::Fail),
            Options::default(),
            Some(tracker.clone()),
            cancellable,
        )
        .await;
        match copied {
            Ok(_) => batch.add(stage, change),
            Err(error) if error.matches(gio::IOErrorEnum::Cancelled) => break,
            Err(error) => {
                let detail = gio_error_detail(&error);
                if ends_backup(&error) || !backup.is_there().await {
                    outcome.stopped = Some(detail);
                    break;
                }
                outcome.failed.push((change.source, detail));
            }
        }
        if batch.is_full() && !backup.place(&mut batch, outcome).await {
            return;
        }
    }
    backup.place(&mut batch, outcome).await;
}

fn ends_backup(error: &glib::Error) -> bool {
    error.matches(gio::IOErrorEnum::NoSpace) || error.matches(gio::IOErrorEnum::ReadOnly)
}

#[derive(Default)]
struct Batch {
    copies: Vec<(PathBuf, Change)>,
    bytes: u64,
    next: usize,
}

impl Batch {
    fn add(&mut self, stage: PathBuf, change: Change) {
        self.bytes += change.bytes;
        self.copies.push((stage, change));
    }

    fn is_full(&self) -> bool {
        self.copies.len() >= BATCH_FILES || self.bytes >= BATCH_BYTES
    }

    fn take(&mut self) -> Vec<(PathBuf, Change)> {
        self.bytes = 0;
        std::mem::take(&mut self.copies)
    }
}

type Failures = Vec<(PathBuf, String)>;

struct Backup {
    task: BackupTask,
    older: PathBuf,
    /// Opened before anything is written, so its sync reports every write that failed.
    opened: File,
}

impl Backup {
    fn begin(task: BackupTask, older: PathBuf, folders: &[Change]) -> io::Result<(Self, Failures)> {
        if !task.is_there() {
            return Err(io::ErrorKind::NotFound.into());
        }
        make_own_folders(&task)?;
        let opened = File::open(&task.root)?;
        clear_unfinished(&task.unfinished())?;
        // It stays where it holds something else.
        if found(&task.unfinished())?.is_none() {
            make_folder(&task.unfinished(), 0o700)?;
        }
        let backup = Self {
            task,
            older,
            opened,
        };
        let mut failed = Vec::new();
        for folder in folders {
            if let Err(error) = backup.add_folder(folder) {
                failed.push((folder.source.clone(), error.to_string()));
            }
        }
        Ok((backup, failed))
    }

    async fn is_there(self: &Arc<Self>) -> bool {
        let backup = self.clone();
        in_background(move || Ok(backup.task.is_there()))
            .await
            .unwrap_or(false)
    }

    fn add_folder(&self, folder: &Change) -> io::Result<()> {
        let mode = fs::metadata(&folder.source)?.mode() & 0o777;
        if folder.replaces {
            self.set_aside(&folder.target)?;
        }
        make_folder(&folder.target, mode | 0o700)
    }

    /// Whether the backup can go on.
    async fn place(self: &Arc<Self>, batch: &mut Batch, outcome: &mut Outcome) -> bool {
        let (backup, copies) = (self.clone(), batch.take());
        if copies.is_empty() {
            return true;
        }
        let count = copies.len();
        match in_background(move || backup.place_stored(copies)).await {
            Ok(failed) => {
                outcome.copied += count - failed.len();
                outcome.failed.extend(failed);
                true
            }
            Err(error) => {
                outcome.stopped = Some(error.to_string());
                false
            }
        }
    }

    fn place_stored(&self, copies: Vec<(PathBuf, Change)>) -> io::Result<Failures> {
        rustix::fs::syncfs(&self.opened)?;
        let mut failed = Vec::new();
        for (stage, change) in copies {
            if let Err(error) = self.place_one(&stage, &change) {
                failed.push((change.source, error.to_string()));
            }
        }
        Ok(failed)
    }

    fn place_one(&self, stage: &Path, change: &Change) -> io::Result<()> {
        if !change.replaces {
            return rename_new(stage, &change.target);
        }
        let aside = self.set_aside(&change.target)?;
        rename_new(stage, &change.target).inspect_err(|_| {
            if let Err(error) = rename_new(&aside, &change.target) {
                tracing::warn!(%error, "an older version stayed in its dated folder");
            }
        })
    }

    fn set_aside(&self, target: &Path) -> io::Result<PathBuf> {
        let below = target
            .strip_prefix(&self.task.root)
            .map_err(io::Error::other)?;
        let aside = self.older.join(below);
        if let Some(parent) = aside.parent() {
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(parent)?;
        }
        rename_new(target, &aside).map(|()| aside)
    }

    fn end(&self, other_dates: &[(PathBuf, PathBuf)]) -> io::Result<()> {
        if !self.task.is_there() {
            return Err(io::ErrorKind::NotFound.into());
        }
        for (source, target) in other_dates {
            if let Err(error) = copy_date(source, target) {
                tracing::debug!(%error, "a date in the backup stays as it is");
            }
        }
        clear_unfinished(&self.task.unfinished())?;
        Ok(rustix::fs::syncfs(&self.opened)?)
    }
}

/// A link in their place could lead the backup anywhere.
fn make_own_folders(task: &BackupTask) -> io::Result<()> {
    let below = task
        .root
        .strip_prefix(&task.drive)
        .map_err(io::Error::other)?;
    let mut folder = task.drive.clone();
    for name in below {
        folder.push(name);
        match found(&folder)? {
            Some(metadata) if metadata.is_dir() => {}
            Some(_) => return Err(io::ErrorKind::NotADirectory.into()),
            None => make_folder(&folder, 0o700)?,
        }
    }
    Ok(())
}

fn make_folder(path: &Path, mode: u32) -> io::Result<()> {
    fs::DirBuilder::new().mode(mode).create(path)
}

/// Removes the copies an earlier backup didn't get to finish, and nothing else.
fn clear_unfinished(folder: &Path) -> io::Result<()> {
    match found(folder)? {
        None => return Ok(()),
        Some(metadata) if metadata.is_dir() => {}
        Some(_) => return Err(io::ErrorKind::NotADirectory.into()),
    }
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if is_unfinished_copy(&entry.file_name()) && !entry.file_type()?.is_dir() {
            fs::remove_file(entry.path())?;
        }
    }
    match fs::remove_dir(folder) {
        Err(error) if error.kind() != io::ErrorKind::DirectoryNotEmpty => Err(error),
        _ => Ok(()),
    }
}

fn is_unfinished_copy(name: &OsStr) -> bool {
    let name = name.as_encoded_bytes();
    name.iter().all(u8::is_ascii_digit)
        || name.starts_with(
            crate::model::hidden_names::HiddenName::Copy
                .prefix()
                .as_bytes(),
        )
}

/// Never replaces what is at `to`.
fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    match rustix::fs::renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        Err(Errno::INVAL | Errno::NOSYS | Errno::OPNOTSUPP) => {
            if found(to)?.is_some() {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
            fs::rename(from, to)
        }
        renamed => Ok(renamed?),
    }
}

fn copy_date(source: &Path, target: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(source)?;
    let time = |seconds, nanoseconds| rustix::fs::Timespec {
        tv_sec: seconds,
        tv_nsec: nanoseconds,
    };
    let times = Timestamps {
        last_access: time(metadata.atime(), metadata.atime_nsec()),
        last_modification: time(metadata.mtime(), metadata.mtime_nsec()),
    };
    Ok(rustix::fs::utimensat(
        CWD,
        target,
        &times,
        AtFlags::SYMLINK_NOFOLLOW,
    )?)
}
