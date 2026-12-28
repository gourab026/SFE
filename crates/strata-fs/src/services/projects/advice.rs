// SPDX-License-Identifier: MIT

//! What in a project is worth a look, by fixed rules over what is known already.

use std::{
    collections::{BTreeMap, BTreeSet},
    os::unix::ffi::OsStrExt,
    path::PathBuf,
};

use super::GitAutomations;
use crate::services::git;

const DAY: i64 = 24 * 60 * 60;

/// A repository a project reaches into.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Repository {
    pub top: PathBuf,
    pub status: git::Status,
    /// Its latest commits, newest first.
    pub commits: Vec<git::Commit>,
}

/// What a security scan found.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Problems {
    /// The worst of it, in words.
    pub found: String,
    /// Tells this scan from the others.
    pub scan: String,
}

/// What the rules look at.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub problems: Option<Problems>,
    /// The targets of items that are not where they were.
    pub missing: BTreeSet<String>,
    /// Files waiting for the project's folder rules.
    pub waiting: BTreeSet<PathBuf>,
    pub repositories: Vec<Repository>,
    pub git: GitAutomations,
}

/// In order of urgency.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Advice {
    Problems(Problems),
    Missing(BTreeSet<String>),
    Waiting(BTreeSet<PathBuf>),
    NotCommitted {
        top: PathBuf,
        changes: usize,
        last_commit: i64,
    },
    NotPushed {
        top: PathBuf,
        commits: usize,
        last_commit: i64,
    },
}

impl Advice {
    /// What a dismissal is saved under.
    pub fn key(&self) -> String {
        match self {
            Self::Problems(_) => "problems".to_owned(),
            Self::Missing(_) => "missing".to_owned(),
            Self::Waiting(_) => "waiting".to_owned(),
            Self::NotCommitted { top, .. } => format!("not-committed {}", top.display()),
            Self::NotPushed { top, .. } => format!("not-pushed {}", top.display()),
        }
    }

    /// Dismissed advice stays away until this changes. It tells which things are meant,
    /// not how many, so that others in the same number are mentioned again.
    pub fn state(&self) -> String {
        match self {
            Self::Problems(problems) => problems.scan.clone(),
            Self::Missing(targets) => fingerprint(targets.iter().map(String::as_bytes)),
            Self::Waiting(files) => {
                fingerprint(files.iter().map(|file| file.as_os_str().as_bytes()))
            }
            Self::NotCommitted { last_commit, .. } | Self::NotPushed { last_commit, .. } => {
                last_commit.to_string()
            }
        }
    }

    fn urgency(&self) -> usize {
        match self {
            Self::Problems(_) => 0,
            Self::Missing(_) => 1,
            Self::Waiting(_) => 2,
            Self::NotCommitted { .. } => 3,
            Self::NotPushed { .. } => 4,
        }
    }
}

/// Names no file, and is short however many there are.
fn fingerprint<'a>(names: impl Iterator<Item = &'a [u8]>) -> String {
    let mut all = Vec::new();
    for name in names {
        all.extend_from_slice(name);
        all.push(0);
    }
    glib::compute_checksum_for_data(glib::ChecksumType::Sha256, &all)
        .map_or_else(String::new, String::from)
}

/// The `limit` most urgent of what several projects need, by project id.
pub fn most_urgent(mut advice: Vec<(String, Advice)>, limit: usize) -> Vec<(String, Advice)> {
    advice.sort_by_key(|(_, advice)| advice.urgency());
    advice.truncate(limit);
    advice
}

/// The advice for a project, the most urgent first. `now` is in seconds since 1970.
pub fn advice(facts: &Facts, dismissed: &BTreeMap<String, String>, now: i64) -> Vec<Advice> {
    let problems = facts.problems.clone().map(Advice::Problems);
    let missing = (!facts.missing.is_empty()).then(|| Advice::Missing(facts.missing.clone()));
    let waiting = (!facts.waiting.is_empty()).then(|| Advice::Waiting(facts.waiting.clone()));
    // Younger work is still going on, and needs no reminder.
    let left_behind = |wanted: bool, days: u16| {
        let repositories = facts.repositories.iter().filter(move |_| wanted);
        repositories.filter(move |repository| {
            let last = repository.commits.first();
            last.is_some_and(|last| now - last.time >= i64::from(days) * DAY)
        })
    };
    let habits = &facts.git;
    let uncommitted = left_behind(habits.remind_uncommitted, habits.uncommitted_days);
    let not_committed = uncommitted.filter_map(|repository| {
        let changes = repository.status.changes + repository.status.conflicts;
        (changes > 0).then(|| Advice::NotCommitted {
            top: repository.top.clone(),
            changes,
            last_commit: repository.commits[0].time,
        })
    });
    let unpushed = left_behind(habits.remind_unpushed, habits.unpushed_days);
    let not_pushed = unpushed.filter_map(|repository| {
        let commits = repository.status.tracking.unwrap_or_default().ahead;
        (commits > 0).then(|| Advice::NotPushed {
            top: repository.top.clone(),
            commits,
            last_commit: repository.commits[0].time,
        })
    });
    [problems, missing, waiting]
        .into_iter()
        .flatten()
        .chain(not_committed)
        .chain(not_pushed)
        .filter(|advice| dismissed.get(&advice.key()) != Some(&advice.state()))
        .collect()
}

#[cfg(test)]
mod tests;
