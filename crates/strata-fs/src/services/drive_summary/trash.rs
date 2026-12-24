// SPDX-License-Identifier: MIT

use std::{
    path::Path,
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};

use crate::services::disk_usage::{Found, Progress, Walk};

const TIME_BUDGET: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TrashSize {
    pub bytes: u64,
    /// There was more than could be added up in time.
    pub is_partial: bool,
}

/// What the Trash of the home folder takes; `None` when `cancel` is set.
pub fn trash_size(cancel: &AtomicBool) -> Option<TrashSize> {
    let trash = glib::user_data_dir().join("Trash").join("files");
    size_within(&trash, TIME_BUDGET, cancel)
}

pub(super) fn size_within(
    folder: &Path,
    budget: Duration,
    cancel: &AtomicBool,
) -> Option<TrashSize> {
    let deadline = Instant::now() + budget;
    let mut ignore = |_: Progress| {};
    let Ok((mut walk, metadata)) = Walk::start(folder, cancel, &mut ignore) else {
        return Some(TrashSize::default());
    };
    let mut pending = vec![(folder.to_path_buf(), metadata)];
    // An empty Trash takes nothing, although its folder does.
    let mut own_bytes = None;
    while let Some((path, metadata)) = pending.pop() {
        let before = walk.bytes;
        let entries = walk.open(&path, &metadata);
        own_bytes.get_or_insert(walk.bytes - before);
        for entry in entries {
            if walk.is_cancelled() {
                return None;
            }
            if let Some(Found::Folder(metadata)) = walk.found(&entry) {
                pending.push((entry.path(), metadata));
            }
        }
        if Instant::now() >= deadline {
            break;
        }
    }
    Some(TrashSize {
        bytes: walk.bytes - own_bytes.unwrap_or_default(),
        is_partial: !pending.is_empty(),
    })
}
