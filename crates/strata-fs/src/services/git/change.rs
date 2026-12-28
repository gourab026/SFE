// SPDX-License-Identifier: MIT

//! The one way to change a repository: its own commands were approved, and it still
//! is in the state the user saw.

use std::{
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

use super::{
    program,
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
}

impl Changer {
    /// `approved` is the fingerprint the user agreed to earlier, if any.
    pub fn open(top: &Path, approved: Option<&str>) -> Result<Self, Denied> {
        let program = program().ok_or(Denied::Unreadable)?;
        let brought = brought_programs(top, &AtomicBool::new(false)).ok_or(Denied::Unreadable)?;
        if !brought.items.is_empty() && approved != Some(brought.fingerprint.as_str()) {
            return Err(Denied::Ask(brought));
        }
        let settings = [("core.fsmonitor", "false"), ("submodule.recurse", "false")];
        Ok(Self {
            program,
            top: top.to_owned(),
            settings: settings
                .map(|(key, value)| (key.into(), value.into()))
                .into(),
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

    pub(super) fn top(&self) -> &Path {
        &self.top
    }

    pub(super) fn locally(
        &self,
        arguments: &[impl AsRef<OsStr>],
        input: impl Into<Vec<u8>>,
    ) -> Result<Vec<u8>, Failure> {
        Run {
            program: self.program,
            top: &self.top,
            settings: &self.settings,
            reach: Reach::Local,
            protocols: "",
            cancel: &AtomicBool::new(false),
        }
        .run(arguments, input.into())
    }
}
