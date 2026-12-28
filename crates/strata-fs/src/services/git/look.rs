// SPDX-License-Identifier: MIT

//! Everything there is to show about a repository at one moment.

use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsStr,
    os::unix::ffi::OsStrExt,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use super::{Branch, ChangedFile, Changer, Count, Denied, HistoryEntry, Trouble, Unfinished};

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Look {
    /// The newest commit, or `None` before the first one. Read before all the rest, so
    /// whatever changes meanwhile is noticed by the action that names it.
    pub head: Option<String>,
    /// `None` when a commit is checked out rather than a branch.
    pub branch: Option<String>,
    pub branches: Vec<Branch>,
    pub remotes: Vec<String>,
    pub files: Vec<ChangedFile>,
    pub counts: BTreeMap<PathBuf, Count>,
    pub last: Option<HistoryEntry>,
    /// A server has the newest commit, so it is no longer changed.
    pub last_sent: bool,
    /// The commits of this branch no server has. Empty without any server.
    pub unsent: BTreeSet<String>,
    pub unfinished: Option<Unfinished>,
    /// Seconds since 1970.
    pub fetched: Option<i64>,
}

impl Look {
    /// The checked out branch, once it has a commit.
    pub fn current(&self) -> Option<&Branch> {
        self.branches.iter().find(|branch| branch.current)
    }

    pub fn to_push(&self) -> usize {
        self.unsent.len()
    }

    /// How many commits the last fetch brought that are missing here.
    pub fn to_pull(&self) -> usize {
        let upstream = self.current().and_then(|branch| branch.upstream.as_ref());
        let tracking = upstream.and_then(|upstream| upstream.tracking);
        tracking.map_or(0, |tracking| tracking.behind)
    }
}

impl Changer {
    pub fn look(&self) -> Result<Look, Denied> {
        let head = self.head()?;
        let files = self.changes()?;
        let not_pushed = self.not_pushed()?;
        Ok(Look {
            branch: self.branch()?.map(|name| short(&name).to_owned()),
            branches: self.branches()?,
            remotes: self.remotes()?,
            counts: self.counts(&files)?,
            files,
            last: self.history(None, 0, 1)?.pop(),
            last_sent: match (&head, &not_pushed) {
                (Some(head), Some(not_pushed)) => !not_pushed.contains(head),
                _ => false,
            },
            unfinished: self.unfinished()?,
            fetched: self.fetched()?,
            unsent: not_pushed.unwrap_or_default(),
            head,
        })
    }

    pub fn remotes(&self) -> Result<Vec<String>, Denied> {
        let output = self.locally(&["remote"], "")?;
        let output = String::from_utf8_lossy(&output);
        Ok(output.lines().map(str::to_owned).collect())
    }

    /// Names the server `address` as `origin`. Nothing is contacted.
    pub fn add_remote(&self, address: &str) -> Result<(), Denied> {
        if !is_usable(address) {
            return Err(Denied::Server(Trouble::Address));
        }
        self.locally(&["remote", "add", "origin", address], "")?;
        Ok(())
    }

    /// The message of `commit` in full.
    pub fn message(&self, commit: &str) -> Result<String, Denied> {
        let message = ["log", "-1", "--no-show-signature", "--format=%B", commit];
        let message = self.locally(&message, "")?;
        Ok(String::from_utf8_lossy(&message).trim_end().to_owned())
    }

    /// Where Git keeps the state of this checkout and that of the whole repository.
    /// Both are the same unless it is a linked worktree.
    pub fn folders(&self) -> Result<[PathBuf; 2], Denied> {
        let folder = |name| -> Result<PathBuf, Denied> {
            let folder = self.locally(&["rev-parse", name], "")?;
            let folder = OsStr::from_bytes(folder.strip_suffix(b"\n").unwrap_or(&folder));
            Ok(self.top().join(folder))
        };
        Ok([folder("--git-dir")?, folder("--git-common-dir")?])
    }

    fn fetched(&self) -> Result<Option<i64>, Denied> {
        let [folder, _] = self.folders()?;
        let modified = folder.join("FETCH_HEAD").metadata();
        let modified = modified.and_then(|metadata| metadata.modified()).ok();
        Ok(modified.and_then(seconds))
    }
}

fn seconds(at: SystemTime) -> Option<i64> {
    let since = at.duration_since(UNIX_EPOCH).ok()?;
    i64::try_from(since.as_secs()).ok()
}

fn short(branch: &str) -> &str {
    branch.strip_prefix("refs/heads/").unwrap_or(branch)
}

/// `https://…`, `ssh://…`, or `git@host:path`.
fn is_usable(address: &str) -> bool {
    if address.starts_with('-') || address.contains(char::is_whitespace) {
        return false;
    }
    let is_url = ["https://", "ssh://"]
        .iter()
        .any(|scheme| address.len() > scheme.len() && address.starts_with(scheme));
    let is_short = address
        .split_once(':')
        .is_some_and(|(host, path)| host.contains('@') && !host.contains('/') && !path.is_empty());
    is_url || is_short
}
