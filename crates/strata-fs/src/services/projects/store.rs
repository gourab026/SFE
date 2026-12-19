// SPDX-License-Identifier: MIT

//! The projects file. Every read and read-modify-write runs on the storage
//! worker, so windows see each other's changes without blocking the interface.

use std::{
    io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use serde::{Deserialize, Serialize};

use super::Project;

const VERSION: u32 = 1;

#[derive(Default, Deserialize, Serialize)]
pub(super) struct Saved {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    projects: Vec<Project>,
}

/// The projects after a read or change; a higher revision is newer.
#[derive(Debug)]
pub struct Snapshot {
    pub revision: u64,
    pub projects: Vec<Project>,
}

static REVISION: AtomicU64 = AtomicU64::new(0);

impl Snapshot {
    fn of(projects: Vec<Project>) -> Self {
        Self {
            revision: REVISION.fetch_add(1, Ordering::Relaxed) + 1,
            projects,
        }
    }
}

fn state_path() -> PathBuf {
    glib::user_data_dir()
        .join(strata_core::product::DIR_NAME)
        .join("projects.json")
}

/// A file that does not parse is an error, so a save can never replace the
/// user's notes with an empty list.
pub(super) fn read(path: &Path) -> io::Result<Vec<Project>> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let saved: Saved = serde_json::from_slice(&bytes).map_err(io::Error::other)?;
    if saved.version > VERSION {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "the projects file was written by a newer version",
        ));
    }
    Ok(saved
        .projects
        .into_iter()
        .filter(|project| project.location().is_some())
        .collect())
}

pub(super) fn edit(path: &Path, edit: impl FnOnce(&mut Vec<Project>)) -> io::Result<Vec<Project>> {
    let mut projects = read(path)?;
    edit(&mut projects);
    let contents = serde_json::to_vec_pretty(&Saved {
        version: VERSION,
        projects: projects.clone(),
    })
    .map_err(io::Error::other)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    crate::storage::atomic_write(path, &contents)?;
    Ok(projects)
}

pub async fn load() -> io::Result<Snapshot> {
    crate::storage::writer::run(|| read(&state_path()).map(Snapshot::of))
        .await
        .map_err(io::Error::other)?
}

/// The change is queued when this is called, not when the answer is awaited.
pub fn change(
    apply: impl FnOnce(&mut Vec<Project>) + Send + 'static,
) -> impl Future<Output = io::Result<Snapshot>> {
    let saved = crate::storage::writer::run(move || edit(&state_path(), apply).map(Snapshot::of));
    async move { saved.await.map_err(io::Error::other)? }
}
