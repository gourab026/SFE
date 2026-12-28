// SPDX-License-Identifier: MIT

//! What a request to a repository touches, and what it would do before it runs. This
//! only reads; the requests themselves are the methods of [`Changer`].

use std::path::PathBuf;

use super::{Change, ChangedFile, Changer, Denied, HistoryEntry};

/// More would not be read before saying yes.
const MOST_COMMITS: usize = 200;

/// A method of [`Changer`] that changes something, with what it is about.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Action {
    Tick(Vec<PathBuf>),
    Untick(Vec<PathBuf>),
    Commit,
    Amend,
    UndoCommit,
    Revert(String),
    RestoreVersion { commit: String, path: PathBuf },
    Discard(Vec<PathBuf>),
    Switch(String),
    DeleteBranch(String),
    MergeUpstream,
    Fetch,
    Pull,
    Push,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Effect {
    /// Only which changes the next commit takes.
    Ticks,
    /// Files in the folder.
    Files,
    /// Commits or branches on this computer.
    History,
    /// Contacts a server.
    Server,
}

/// What would change, as far as this computer knows without asking a server.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Preview {
    pub files: Vec<(Change, PathBuf)>,
    /// Made, sent, taken back or lost, newest first.
    pub commits: Vec<HistoryEntry>,
}

impl Action {
    pub fn effects(&self) -> &'static [Effect] {
        match self {
            Self::Tick(_) | Self::Untick(_) => &[Effect::Ticks],
            Self::Commit | Self::Amend | Self::UndoCommit | Self::DeleteBranch(_) => {
                &[Effect::History]
            }
            Self::RestoreVersion { .. } | Self::Discard(_) | Self::Switch(_) => &[Effect::Files],
            Self::Revert(_) | Self::MergeUpstream => &[Effect::Files, Effect::History],
            Self::Fetch | Self::Push => &[Effect::Server],
            Self::Pull => &[Effect::Files, Effect::History, Effect::Server],
        }
    }
}

impl Changer {
    pub fn preview(&self, action: &Action) -> Result<Preview, Denied> {
        let files = |files| Preview {
            files,
            ..Preview::default()
        };
        Ok(match action {
            Action::Tick(paths) => files(self.files_of(paths, |file| file.unticked)?),
            Action::Untick(paths) => files(self.files_of(paths, |file| file.ticked)?),
            Action::Discard(paths) => {
                files(self.files_of(paths, |file| file.unticked.or(file.ticked))?)
            }
            Action::Commit => files(self.ticked_files()?),
            Action::Amend => Preview {
                files: self.ticked_files()?,
                commits: vec![self.entry("HEAD")?],
            },
            Action::UndoCommit => Preview {
                commits: vec![self.entry("HEAD")?],
                ..Preview::default()
            },
            Action::Revert(commit) => Preview {
                files: named(self.committed_files(commit)?),
                commits: vec![self.entry(commit)?],
            },
            Action::RestoreVersion { path, .. } => files(vec![(Change::Modified, path.clone())]),
            Action::Switch(name) => files(named(
                self.files_between("HEAD", &format!("refs/heads/{name}"))?,
            )),
            Action::DeleteBranch(name) => self.lost_with(name)?,
            Action::MergeUpstream | Action::Pull => self.incoming()?,
            Action::Push => Preview {
                commits: self.entries(&["HEAD", "--not", "--remotes"], MOST_COMMITS)?,
                ..Preview::default()
            },
            Action::Fetch => Preview::default(),
        })
    }

    fn files_of(
        &self,
        paths: &[PathBuf],
        change: impl Fn(&ChangedFile) -> Option<Change>,
    ) -> Result<Vec<(Change, PathBuf)>, Denied> {
        let files = self.changes()?.into_iter();
        let chosen = files.filter(|file| paths.contains(&file.path));
        Ok(chosen
            .filter_map(|file| Some((change(&file)?, file.path)))
            .collect())
    }

    fn ticked_files(&self) -> Result<Vec<(Change, PathBuf)>, Denied> {
        let files = self.changes()?.into_iter();
        Ok(files
            .filter_map(|file| Some((file.ticked?, file.path)))
            .collect())
    }

    /// The commits nothing else holds.
    fn lost_with(&self, name: &str) -> Result<Preview, Denied> {
        let (branch, except) = (format!("refs/heads/{name}"), format!("--exclude={name}"));
        let range = [
            branch.as_str(),
            "--not",
            &except,
            "--branches",
            "--remotes",
            "--tags",
        ];
        Ok(Preview {
            commits: self.entries(&range, MOST_COMMITS)?,
            ..Preview::default()
        })
    }

    /// What the last fetch brought.
    fn incoming(&self) -> Result<Preview, Denied> {
        let upstream = self.upstream()?;
        let base = self.locally(&["merge-base", "HEAD", &upstream], "")?;
        let base = String::from_utf8_lossy(&base);
        Ok(Preview {
            files: named(self.files_between(base.trim(), &upstream)?),
            commits: self.entries(&[&format!("HEAD..{upstream}")], MOST_COMMITS)?,
        })
    }
}

fn named(files: Vec<super::CommittedFile>) -> Vec<(Change, PathBuf)> {
    let files = files.into_iter();
    files.map(|file| (file.change, file.path)).collect()
}
