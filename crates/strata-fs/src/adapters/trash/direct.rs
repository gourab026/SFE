// SPDX-License-Identifier: MIT

//! Deletes items of the Trash where they lie on disk.
//!
//! Through `trash:///`, GVfs sends its metadata service one message for every file
//! inside. Some ten thousand of them keep that service busy for minutes, and every
//! program that asks it something waits, the window manager included.

use std::{
    fs, io,
    os::{fd::AsRawFd, unix::fs::PermissionsExt},
    path::{Path, PathBuf},
};

use gio::prelude::*;

use super::super::{
    MountTable,
    directory_summary::DirectorySummary,
    local_operations::{Deadline, delete_local_item},
    mount_watch,
    trash_restore::{info_path_for_files_path, is_own_trash, target_path},
    trash_support::{TrashError, TrashFailure},
};

/// The `files` folders of the user's Trash, the one in the home folder first.
#[derive(Clone)]
pub(in crate::adapters) struct TrashFolders {
    pub(super) files: Vec<PathBuf>,
    pub(super) uid: u32,
}

#[derive(Debug)]
struct Place {
    item: PathBuf,
    /// Says where the item came from; without it nothing can be restored.
    note: PathBuf,
}

impl TrashFolders {
    pub(in crate::adapters) fn current() -> Self {
        let uid = rustix::process::getuid().as_raw();
        let home = glib::user_data_dir().join("Trash");
        Self {
            files: Self::list(&home, &mount_watch::latest(), uid),
            uid,
        }
    }

    pub(super) fn list(home_trash: &Path, mounts: &MountTable, uid: u32) -> Vec<PathBuf> {
        let mut files = vec![home_trash.join("files")];
        for mount in mounts.non_virtual_mounts() {
            files.push(mount.join(format!(".Trash-{uid}")).join("files"));
            files.push(mount.join(".Trash").join(uid.to_string()).join("files"));
        }
        files
    }

    /// Deletes the item `info` describes, which needs its `standard::target-uri`.
    /// `None` when it does not lie directly in one of these folders; GVfs has to
    /// decide then.
    pub(in crate::adapters) async fn delete(
        &self,
        info: &gio::FileInfo,
        cancellable: &gio::Cancellable,
        workers: Option<usize>,
        deadline: Deadline,
    ) -> Option<Result<(), TrashError>> {
        let target = target_path(info)?;
        let folders = self.clone();
        let place = gio::spawn_blocking(move || folders.place(&target))
            .await
            .ok()
            .flatten()?;
        let delete = || {
            let (item, cancellable) = (place.item.clone(), cancellable.clone());
            delete_local_item(item, cancellable, workers, deadline.clone())
        };
        let mut deleted = delete().await;
        if deleted
            .as_ref()
            .is_err_and(|error| error.failure != TrashFailure::Cancelled)
        {
            let (item, cancellable) = (place.item.clone(), cancellable.clone());
            let unlocked = gio::spawn_blocking(move || unlock_folders(&item, &cancellable)).await;
            if unlocked.unwrap_or_default() {
                deleted = delete().await;
            }
        }
        let finished = gio::spawn_blocking(move || place.finish(deleted)).await;
        Some(finished.unwrap_or_else(|_| {
            let stopped = crate::i18n::tr("The deletion stopped unexpectedly");
            Err(TrashError::permanent(glib::Error::new(
                gio::IOErrorEnum::Failed,
                &stopped,
            )))
        }))
    }

    /// Counts what is inside the folder `info` describes. `None` as for [`Self::delete`].
    pub(super) async fn measure(
        &self,
        info: &gio::FileInfo,
        cancellable: &gio::Cancellable,
    ) -> Option<DirectorySummary> {
        let target = target_path(info)?;
        let (folders, cancellable) = (self.clone(), cancellable.clone());
        let measure = move || Some(count_inside(folders.place(&target)?.item, &cancellable));
        gio::spawn_blocking(measure).await.ok().flatten()
    }

    fn place(&self, target: &Path) -> Option<Place> {
        let files = target.parent()?;
        target.file_name()?;
        if !self.files.iter().any(|known| known == files) {
            return None;
        }
        // The home folder is the user's own; a drive could bring a link to elsewhere.
        let is_home = self.files.first().is_some_and(|home| home == files);
        let is_folder = |path: &Path| path.symlink_metadata().is_ok_and(|found| found.is_dir());
        if !is_home && !(is_folder(files) && is_own_trash(files.parent()?, self.uid)) {
            return None;
        }
        Some(Place {
            item: target.to_owned(),
            note: info_path_for_files_path(target)?,
        })
    }
}

fn count_inside(folder: PathBuf, cancellable: &gio::Cancellable) -> DirectorySummary {
    let mut summary = DirectorySummary::default();
    let mut left = vec![folder];
    while let Some(folder) = left.pop() {
        let Ok(entries) = fs::read_dir(folder) else {
            summary.issues.unreadable = true;
            continue;
        };
        for entry in entries {
            if cancellable.is_cancelled() {
                return summary;
            }
            // Neither follows links.
            let found = entry.and_then(|entry| Ok((entry.path(), entry.metadata()?)));
            let Ok((path, metadata)) = found else {
                summary.issues.unreadable = true;
                continue;
            };
            summary.item_count += 1;
            if metadata.is_dir() {
                left.push(path);
            } else if metadata.is_file() {
                summary.total_size += metadata.len();
            }
        }
    }
    summary
}

/// Makes write-protected folders in `folder` deletable, as GVfs does; Go's module
/// cache is full of them. Returns whether any was.
fn unlock_folders(folder: &Path, cancellable: &gio::Cancellable) -> bool {
    let flags = rustix::fs::OFlags::PATH
        | rustix::fs::OFlags::DIRECTORY
        | rustix::fs::OFlags::NOFOLLOW
        | rustix::fs::OFlags::CLOEXEC;
    let Ok(opened) = rustix::fs::open(folder, flags, rustix::fs::Mode::empty()) else {
        return false;
    };
    // Goes through the open folder, so a link put in its place is never followed.
    let folder = PathBuf::from(format!("/proc/self/fd/{}", opened.as_raw_fd()));
    let Ok(mode) = folder.metadata().map(|found| found.permissions().mode()) else {
        return false;
    };
    let mut unlocked = mode & 0o700 != 0o700
        && fs::set_permissions(&folder, fs::Permissions::from_mode(mode | 0o700)).is_ok();
    for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
        if cancellable.is_cancelled() {
            break;
        }
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            unlocked |= unlock_folders(&entry.path(), cancellable);
        }
    }
    unlocked
}

impl Place {
    /// The note goes last, so an item that is still there can still be restored.
    fn finish(&self, deleted: Result<(), TrashError>) -> Result<(), TrashError> {
        if let Err(error) = deleted {
            let is_gone = self
                .item
                .symlink_metadata()
                .is_err_and(|error| error.kind() == io::ErrorKind::NotFound);
            if error.failure == TrashFailure::Cancelled || !is_gone {
                return Err(error);
            }
        }
        if let Err(error) = fs::remove_file(&self.note)
            && error.kind() != io::ErrorKind::NotFound
        {
            // The Trash lists items, not notes, so this one is not shown any more.
            tracing::warn!(error_kind = ?error.kind(), "trash note not removed");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
