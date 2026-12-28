// SPDX-License-Identifier: MIT

//! The one way to change a repository: its own commands were approved, and it still
//! is in the state the user saw.

use std::{
    ffi::{OsStr, OsString},
    io,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

use super::{
    Online, Trouble, Unfinished, program,
    run::{Failure, Reach, Run},
    trust::{Programs, brought_programs},
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Denied {
    /// Git is missing, or the repository's settings cannot be checked.
    Unreadable,
    /// The repository brings commands the user has not approved in this form.
    Ask(Programs),
    /// Something else changed the repository since the user looked at it.
    Moved,
    /// The file has no lines that could be ticked one by one.
    WholeFileOnly,
    /// The conflict in it has to be solved first.
    Conflict,
    /// The folder is a repository of its own.
    OtherRepository,
    /// Git does not allow this branch name.
    BadName,
    /// This file could not be moved to the Trash, so it was left alone.
    NotInTrash(PathBuf),
    NotWritten(PathBuf, io::ErrorKind),
    /// Changes that are not committed are in the way, in these files.
    WouldOverwrite(Vec<PathBuf>),
    /// A merge or the like has to be finished first.
    Unfinished(Unfinished),
    /// A commit is checked out rather than a branch.
    NoBranch,
    /// This is not done for a commit that joined two branches.
    MergeCommit,
    /// The commit is already on a server.
    Sent,
    /// The branch follows none on a server.
    NoUpstream,
    NoRemote,
    /// None of these is the usual one to push to.
    WhichRemote(Vec<String>),
    /// The server has this many commits that are missing here, and the other way round.
    BothChanged(usize),
    /// The server has commits that are missing here, so nothing was pushed.
    ServerAhead,
    Server(Trouble),
    Failed(Failure),
}

impl From<Failure> for Denied {
    fn from(failure: Failure) -> Self {
        Self::Failed(failure)
    }
}

#[derive(Debug)]
pub struct Changer {
    program: &'static Path,
    top: PathBuf,
    settings: Vec<(OsString, OsString)>,
    pub(super) protocols: &'static str,
}

impl Changer {
    /// `approved` is the fingerprint the user agreed to earlier, if any.
    pub fn open(top: &Path, approved: Option<&str>) -> Result<Self, Denied> {
        let program = program().ok_or(Denied::Unreadable)?;
        let brought = brought_programs(top, &AtomicBool::new(false)).ok_or(Denied::Unreadable)?;
        if !brought.items.is_empty() && approved != Some(brought.fingerprint.as_str()) {
            return Err(Denied::Ask(brought));
        }
        let settings = [
            ("core.fsmonitor", "false"),
            // Reading must not take the lock a terminal may need.
            ("diff.autoRefreshIndex", "false"),
            ("submodule.recurse", "false"),
            ("merge.autoStash", "false"),
            ("merge.conflictStyle", "diff3"),
            // A server that sends nothing for a minute is given up.
            ("http.lowSpeedLimit", "1"),
            ("http.lowSpeedTime", "60"),
        ];
        Ok(Self {
            program,
            top: top.to_owned(),
            settings: settings
                .map(|(key, value)| (key.into(), value.into()))
                .into(),
            protocols: "https:ssh",
        })
    }

    /// The checked out commit, or `None` before the first one.
    pub fn head(&self) -> Result<Option<String>, Denied> {
        match self.locally(&["rev-parse", "--verify", "--quiet", "HEAD"], "") {
            Ok(id) => Ok(Some(String::from_utf8_lossy(&id).trim().to_owned())),
            Err(Failure::Refused(refusal)) if refusal.code == Some(1) => Ok(None),
            Err(failure) => Err(failure.into()),
        }
    }

    /// Commits what is ticked and returns the new commit. `seen` is the commit the
    /// user saw as the newest.
    pub fn commit(&self, message: &str, seen: Option<&str>) -> Result<Option<String>, Denied> {
        if self.head()?.as_deref() != seen {
            return Err(Denied::Moved);
        }
        self.locally(&["commit", "--quiet", "--file=-"], message)?;
        self.head()
    }

    /// The checked out branch in full, such as `refs/heads/main`.
    pub(super) fn branch(&self) -> Result<Option<String>, Denied> {
        match self.locally(&["symbolic-ref", "--quiet", "HEAD"], "") {
            Ok(name) => Ok(Some(String::from_utf8_lossy(&name).trim().to_owned())),
            Err(Failure::Refused(refusal)) if refusal.code == Some(1) => Ok(None),
            Err(failure) => Err(failure.into()),
        }
    }

    pub(super) fn refuse_moved(&self, seen: &str) -> Result<(), Denied> {
        if self.head()?.as_deref() == Some(seen) {
            Ok(())
        } else {
            Err(Denied::Moved)
        }
    }

    pub(super) fn top(&self) -> &Path {
        &self.top
    }

    pub(super) fn locally(
        &self,
        arguments: &[impl AsRef<OsStr>],
        input: impl Into<Vec<u8>>,
    ) -> Result<Vec<u8>, Failure> {
        let run = Run {
            program: self.program,
            top: &self.top,
            settings: &self.settings,
            reach: Reach::Local,
            protocols: "",
            cancel: &AtomicBool::new(false),
            progress: &|_| {},
        };
        run.run(arguments, input.into())
    }

    pub(super) fn remotely(
        &self,
        arguments: &[&str],
        online: Online<'_>,
    ) -> Result<Vec<u8>, Failure> {
        let run = Run {
            program: self.program,
            top: &self.top,
            settings: &self.settings,
            reach: Reach::Server,
            protocols: self.protocols,
            cancel: online.cancel,
            progress: online.progress,
        };
        run.run(arguments, Vec::new())
    }
}
