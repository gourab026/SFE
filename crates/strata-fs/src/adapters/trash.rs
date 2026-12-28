// SPDX-License-Identifier: MIT

//! Empties the Trash, independent of browser widgets.

use std::{path::Path, time::Instant};

use gio::prelude::*;

use super::{ActiveOperation, local_operations::Deadline, trash_support::TrashError};

mod direct;

pub(super) use direct::TrashFolders;

pub struct EmptyTrashOutcome {
    pub(crate) deleted: usize,
    pub failed: usize,
    /// Capped at 8 messages regardless of `failed`.
    pub errors: Vec<String>,
}

impl EmptyTrashOutcome {
    async fn record_deletion(
        &mut self,
        file: &gio::File,
        info: &gio::FileInfo,
        result: Result<(), glib::Error>,
    ) {
        let Err(error) = result else {
            self.deleted += 1;
            return;
        };
        if already_removed(file, &error).await {
            self.deleted += 1;
            return;
        }
        self.record_failure(&info.display_name(), &error);
    }

    fn record_direct(&mut self, info: &gio::FileInfo, result: Result<(), TrashError>) {
        let Err(error) = result else {
            self.deleted += 1;
            return;
        };
        let name = info.display_name();
        let label = match &error.child {
            Some(child) => Path::new(name.as_str()).join(child).display().to_string(),
            None => name.into(),
        };
        self.record_failure(&label, &error.error);
    }

    fn record_failure(&mut self, label: &str, error: &glib::Error) {
        self.failed += 1;
        if self.errors.len() < 8 {
            self.errors.push(format!("{label}: {error}"));
        }
    }
}

/// gvfs reports a generic failure when its expunge rename fails after the item is already gone (#1854).
async fn already_removed(file: &gio::File, error: &glib::Error) -> bool {
    if error.matches(gio::IOErrorEnum::NotFound) {
        return true;
    }
    if error.matches(gio::IOErrorEnum::Cancelled) {
        return false;
    }
    file.query_info_future(
        "standard::type",
        gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS,
        glib::Priority::DEFAULT,
    )
    .await
    .is_err_and(|probe| probe.matches(gio::IOErrorEnum::NotFound))
}

/// Deletes one batch at a time, independently of any prior measurement's budget or truncation.
pub async fn empty_trash(
    root: &gio::File,
    on_progress: impl FnMut(usize),
) -> Result<EmptyTrashOutcome, glib::Error> {
    let mut run = EmptyRun::start();
    let result = empty_releasing(root, TrashFolders::current(), &mut run, on_progress).await;
    run.ended = Some(result.is_ok());
    result
}

/// Records how emptying went, also when it is dropped halfway. Counts only: names in
/// the Trash are private.
struct EmptyRun {
    started: Instant,
    deleted: usize,
    failed: usize,
    ended: Option<bool>,
    /// Stops the deleting threads too, which outlive a dropped future.
    cancellable: gio::Cancellable,
}

impl EmptyRun {
    fn start() -> Self {
        tracing::info!("emptying the trash");
        Self {
            started: Instant::now(),
            deleted: 0,
            failed: 0,
            ended: None,
            cancellable: gio::Cancellable::new(),
        }
    }
}

impl Drop for EmptyRun {
    fn drop(&mut self) {
        let result = match self.ended {
            Some(true) => "finished",
            Some(false) => "stopped by an error",
            None => {
                self.cancellable.cancel();
                "cancelled"
            }
        };
        tracing::info!(
            result,
            deleted = self.deleted,
            failed = self.failed,
            elapsed_ms = self.started.elapsed().as_millis() as u64,
            "emptying the trash ended"
        );
    }
}

async fn empty_releasing(
    root: &gio::File,
    folders: TrashFolders,
    run: &mut EmptyRun,
    mut on_progress: impl FnMut(usize),
) -> Result<EmptyTrashOutcome, glib::Error> {
    let operation = ActiveOperation::begin([]);
    operation
        .release_lexically(folders.files.clone(), &gio::Cancellable::new())
        .await;
    let enumerator = root
        .enumerate_children_future(
            "standard::name,standard::display-name,standard::target-uri",
            gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS,
            glib::Priority::DEFAULT,
        )
        .await?;
    let mut outcome = EmptyTrashOutcome {
        deleted: 0,
        failed: 0,
        errors: Vec::new(),
    };
    loop {
        let children = enumerator
            .next_files_future(64, glib::Priority::DEFAULT)
            .await?;
        if children.is_empty() {
            break;
        }
        for info in children {
            let file = root.child(info.name());
            let direct = folders.delete(&info, &run.cancellable, None, Deadline::default());
            if let Some(result) = direct.await {
                outcome.record_direct(&info, result);
            } else {
                let result = file.delete_future(glib::Priority::DEFAULT).await;
                outcome.record_deletion(&file, &info, result).await;
            }
            (run.deleted, run.failed) = (outcome.deleted, outcome.failed);
        }
        on_progress(outcome.deleted + outcome.failed);
    }
    Ok(outcome)
}

#[cfg(test)]
mod tests;
