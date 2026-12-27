// SPDX-License-Identifier: MIT

//! How much of each project changed on each day. A file's date only tells its last
//! change, so the counts are kept: numbers by day, never a file's name.

use std::{
    collections::{BTreeMap, HashMap},
    io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use super::Summary;
use crate::services::drive_summary::{Day, day_of};

const VERSION: u32 = 1;
/// How many days are kept, today included: enough for five weeks of a calendar.
pub const ACTIVITY_DAYS: usize = 35;

/// What the last look at a project found, with the days before it.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct Activity {
    /// Files changed on each day.
    pub days: BTreeMap<Day, u64>,
    /// Files changed in the seven days before it was measured.
    pub changed_lately: usize,
    /// The latest change to any file, in seconds since 1970.
    pub last_changed: Option<i64>,
    pub bytes: u64,
    pub partial: bool,
    pub measured: Day,
}

impl Activity {
    /// Takes over what was `found`. A day keeps its highest count: files changed again
    /// since then no longer count for it.
    pub(super) fn note(&mut self, found: &Summary, today: Day) {
        for (day, files) in &found.days {
            let known = self.days.entry(*day).or_default();
            *known = (*known).max(*files);
        }
        self.days.retain(|day, _| is_kept(*day, today));
        self.changed_lately = found.changed_lately;
        self.last_changed = found.last_changed;
        self.bytes = found.bytes;
        self.partial = found.partial;
        self.measured = today;
    }

    /// The files changed on each of the last [`ACTIVITY_DAYS`], today last.
    pub fn until(&self, today: Day) -> Vec<u64> {
        (0..ACTIVITY_DAYS as Day)
            .rev()
            .map(|ago| self.days.get(&(today - ago)).copied().unwrap_or_default())
            .collect()
    }
}

/// Whether `day` is one of the last [`ACTIVITY_DAYS`].
pub(super) fn is_kept(day: Day, today: Day) -> bool {
    (0..ACTIVITY_DAYS as Day).contains(&(today - day))
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct Saved {
    version: u32,
    /// By project id.
    projects: HashMap<String, Activity>,
}

fn state_path() -> PathBuf {
    strata_core::storage::state_directory().join("project-activity.json")
}

/// A damaged file reads as empty, since it can be counted again. One a newer version
/// wrote is an error, so that it is never replaced.
fn read(path: &Path) -> io::Result<Saved> {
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
            "the project activity file was written by a newer version",
        ));
    }
    Ok(serde_json::from_slice(&bytes).unwrap_or_default())
}

fn write(path: &Path, mut saved: Saved) -> io::Result<()> {
    saved.version = VERSION;
    let contents = serde_json::to_vec(&saved).map_err(io::Error::other)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    crate::storage::atomic_write(path, &contents)
}

pub(super) fn note_in(path: &Path, id: &str, found: &Summary, today: Day) -> io::Result<Activity> {
    let mut saved = read(path)?;
    let activity = saved.projects.entry(id.to_owned()).or_default();
    activity.note(found, today);
    let noted = activity.clone();
    write(path, saved)?;
    Ok(noted)
}

pub(super) fn forget_in(path: &Path, id: &str) -> io::Result<()> {
    let mut saved = read(path)?;
    if saved.projects.remove(id).is_some() {
        write(path, saved)?;
    }
    Ok(())
}

pub(super) fn read_all(path: &Path) -> io::Result<HashMap<String, Activity>> {
    read(path).map(|saved| saved.projects)
}

fn today() -> io::Result<Day> {
    glib::DateTime::now_local()
        .map(|now| day_of(&now))
        .map_err(io::Error::other)
}

/// What is known of every project, by id.
pub async fn load_activity() -> io::Result<HashMap<String, Activity>> {
    crate::storage::writer::run(|| read_all(&state_path()))
        .await
        .map_err(io::Error::other)?
}

/// Keeps what was found in the project `id`, and gives back all that is known of it.
pub async fn note_activity(id: String, found: Summary) -> io::Result<Activity> {
    crate::storage::writer::run(move || note_in(&state_path(), &id, &found, today()?))
        .await
        .map_err(io::Error::other)?
}

/// The change is queued when this is called, not when the answer is awaited.
pub fn forget_activity(id: String) -> impl Future<Output = io::Result<()>> {
    let forgotten = crate::storage::writer::run(move || forget_in(&state_path(), &id));
    async move { forgotten.await.map_err(io::Error::other)? }
}

#[cfg(test)]
mod tests;
