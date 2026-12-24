// SPDX-License-Identifier: MIT

//! Every read and change goes through the storage worker, off the interface thread.

use std::{
    collections::{BTreeMap, HashSet},
    io,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex, PoisonError},
};

use serde::{Deserialize, Serialize};

use super::{CleanUp, Day, Drive, FREE_DAYS, day_of, drive_key};

const VERSION: u32 = 1;
/// A drive not seen for this long is forgotten.
const FORGOTTEN_AFTER: Day = 400;

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct Saved {
    version: u32,
    /// By [`drive_key`].
    pub drives: BTreeMap<String, Drive>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clean_up: Option<CleanUp>,
}

impl Saved {
    fn forget_old(&mut self, today: Day) {
        for drive in self.drives.values_mut() {
            drive.free.retain(|day, _| *day >= today - FREE_DAYS);
        }
        self.drives.retain(|_, drive| {
            !drive.free.is_empty()
                || drive
                    .latest()
                    .is_some_and(|count| count.day >= today - FORGOTTEN_AFTER)
        });
    }
}

fn state_path() -> PathBuf {
    strata_core::storage::state_directory().join("drives.json")
}

/// A damaged file reads as empty: what it held can be counted again. One a newer
/// version wrote is an error, so that it is never replaced.
pub(super) fn read(path: &Path) -> io::Result<Saved> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Saved::default()),
        Err(error) => return Err(error),
    };
    #[derive(Deserialize)]
    struct Version {
        version: u32,
    }
    if serde_json::from_slice::<Version>(&bytes).is_ok_and(|saved| saved.version > VERSION) {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "the drives file was written by a newer version",
        ));
    }
    Ok(serde_json::from_slice(&bytes).unwrap_or_default())
}

pub(super) fn edit(path: &Path, today: Day, edit: impl FnOnce(&mut Saved)) -> io::Result<Saved> {
    let mut saved = read(path)?;
    edit(&mut saved);
    saved.version = VERSION;
    saved.forget_old(today);
    let contents = serde_json::to_vec(&saved).map_err(io::Error::other)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    crate::storage::atomic_write(path, &contents)?;
    Ok(saved)
}

fn today() -> io::Result<Day> {
    glib::DateTime::now_local()
        .map(|now| day_of(&now))
        .map_err(io::Error::other)
}

pub async fn load() -> io::Result<Saved> {
    crate::storage::writer::run(|| read(&state_path()))
        .await
        .map_err(io::Error::other)?
}

/// The change is queued when this is called, not when the answer is awaited.
pub fn change(
    apply: impl FnOnce(&mut Saved) + Send + 'static,
) -> impl Future<Output = io::Result<Saved>> {
    let saved = crate::storage::writer::run(move || edit(&state_path(), today()?, apply));
    async move { saved.await.map_err(io::Error::other)? }
}

/// Records the free space of the drive at `root`, once a day. Asks the disk.
pub fn note_free(root: &Path, (total, free): (u64, u64)) {
    static NOTED: LazyLock<Mutex<HashSet<(PathBuf, u64, Day)>>> = LazyLock::new(Mutex::default);
    let Ok(today) = today() else {
        return;
    };
    let is_new = NOTED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert((root.to_path_buf(), total, today));
    if !is_new {
        return;
    }
    let key = drive_key(root);
    drop(crate::storage::writer::run(move || {
        let path = state_path();
        let is_known = read(&path).is_ok_and(|saved| {
            let drive = saved.drives.get(&key);
            drive.is_some_and(|drive| drive.free.contains_key(&today))
        });
        if is_known {
            return;
        }
        let noted = edit(&path, today, |saved| {
            let drive = saved.drives.entry(key).or_default();
            drive.free.insert(today, free);
        });
        if let Err(error) = noted {
            tracing::debug!(%error, "unable to record free space");
        }
    }));
}
