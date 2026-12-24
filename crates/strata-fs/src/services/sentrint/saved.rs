// SPDX-License-Identifier: MIT

//! What SFE remembers about scans between runs. The key is not here: it is in the keyring.

use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use super::{Id, Report, Severity};
use crate::{
    model::Location,
    services::{
        git::GitHubRepository,
        projects::{location_from_target, target_for},
    },
    storage::writer::{self, Policy},
};

const VERSION: u32 = 1;

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct Saved {
    version: u32,
    /// `None` when no account is connected.
    pub account: Option<SavedAccount>,
    /// By the project's id.
    pub projects: BTreeMap<String, ProjectScans>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SavedAccount {
    /// As of the last answer that named it.
    pub scans_left: u32,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct ProjectScans {
    /// Sent to the service, and not known to have ended.
    pub running: Option<ScannedCommit>,
    pub last: Option<FinishedScan>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ScannedCommit {
    pub scan: Id,
    pub workspace: Id,
    pub repository: GitHubRepository,
    /// The repository's folder on this computer, as a URI.
    folder: String,
    /// The remote's name in Git, never its address.
    pub remote: String,
    pub branch: String,
    pub commit: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct FinishedScan {
    pub of: ScannedCommit,
    /// In seconds since 1970.
    pub finished: i64,
    pub problems: Problems,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct Problems {
    pub critical: u32,
    pub high: u32,
    pub medium: u32,
    pub low: u32,
}

/// What a scan is about, before the service gave it an identifier.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Pushed {
    pub top: PathBuf,
    pub repository: GitHubRepository,
    /// The remote's name in Git, never its address.
    pub remote: String,
    pub branch: String,
    pub commit: String,
}

impl ScannedCommit {
    pub fn new(pushed: Pushed, workspace: Id, scan: Id) -> Option<Self> {
        Some(Self {
            scan,
            workspace,
            repository: pushed.repository,
            folder: target_for(&Location::local(pushed.top))?,
            remote: pushed.remote,
            branch: pushed.branch,
            commit: pushed.commit,
        })
    }

    pub fn top(&self) -> Option<PathBuf> {
        let location = location_from_target(&self.folder)?;
        location.native_path().map(Path::to_path_buf)
    }
}

impl Problems {
    pub fn total(self) -> u32 {
        [self.critical, self.high, self.medium, self.low]
            .into_iter()
            .fold(0, u32::saturating_add)
    }

    /// From the worst to the least.
    pub fn by_severity(self) -> [(Severity, u32); 4] {
        [
            (Severity::Critical, self.critical),
            (Severity::High, self.high),
            (Severity::Medium, self.medium),
            (Severity::Low, self.low),
        ]
    }
}

impl From<&Report> for Problems {
    fn from(report: &Report) -> Self {
        Self {
            critical: report.critical,
            high: report.high,
            medium: report.medium,
            low: report.low,
        }
    }
}

fn state_path() -> PathBuf {
    glib::user_data_dir()
        .join(strata_core::product::DIR_NAME)
        .join("security-scans.json")
}

/// A damaged or newer file counts as none: the service still has the results.
pub(super) fn read(path: &Path) -> io::Result<Saved> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Saved::default()),
        Err(error) => return Err(error),
    };
    let saved: Saved = serde_json::from_slice(&bytes).map_err(io::Error::other)?;
    if saved.version > VERSION {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "the security scans file was written by a newer version",
        ));
    }
    Ok(saved)
}

pub async fn load() -> io::Result<Saved> {
    writer::run(|| read(&state_path()))
        .await
        .map_err(io::Error::other)?
}

/// Queues the state to be written, and replaces one that still waits.
pub fn save(state: &Saved) {
    let state = Saved {
        version: VERSION,
        ..state.clone()
    };
    match serde_json::to_vec_pretty(&state) {
        Ok(contents) => drop(writer::save(
            state_path(),
            Some(contents),
            Policy::State,
            Some("unable to save the security scans"),
        )),
        Err(error) => tracing::warn!(%error, "unable to write the security scans"),
    }
}

#[cfg(test)]
mod tests;
