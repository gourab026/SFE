// SPDX-License-Identifier: MIT

//! What one commit changed, and actions that start from an older commit.

use std::{
    collections::BTreeSet,
    ffi::OsStr,
    io,
    path::{Path, PathBuf},
};

use super::{
    Change, Changer, Count, Denied, Diff, Failure, Unfinished,
    changes::{DIFF, change_of, path_of},
    picks::read_counts,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CommittedFile {
    pub path: PathBuf,
    /// The name before a rename or copy.
    pub from: Option<PathBuf>,
    pub change: Change,
    /// `None` for files without lines, such as pictures.
    pub count: Option<Count>,
}

impl Changer {
    /// How many commits the checked out branch has.
    pub fn history_length(&self) -> Result<usize, Denied> {
        if self.head()?.is_none() {
            return Ok(0);
        }
        let count = self.locally(&["rev-list", "--count", "HEAD", "--"], "")?;
        let count = String::from_utf8_lossy(&count);
        count.trim().parse().map_err(|_| Denied::Unreadable)
    }

    /// The commits of this branch no server has. `None` without any server.
    pub fn not_pushed(&self) -> Result<Option<BTreeSet<String>>, Denied> {
        if self.head()?.is_none() || self.locally(&["remote"], "")?.is_empty() {
            return Ok(None);
        }
        let ids = self.locally(&["rev-list", "HEAD", "--not", "--remotes", "--"], "")?;
        let ids = String::from_utf8_lossy(&ids);
        Ok(Some(ids.lines().map(str::to_owned).collect()))
    }

    /// The files `commit` changed. A merge is compared with the branch it was made on.
    pub fn committed_files(&self, commit: &str) -> Result<Vec<CommittedFile>, Denied> {
        self.files_between(&self.parent_of(commit)?, commit)
    }

    /// The files that differ from `before` to `after`.
    pub(super) fn files_between(
        &self,
        before: &str,
        after: &str,
    ) -> Result<Vec<CommittedFile>, Denied> {
        let changes = [
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--find-renames",
            "--name-status",
            "-z",
            before,
            after,
            "--",
        ];
        let names = self.locally(&changes, "")?;
        let numbers = changes.map(|part| match part {
            "--name-status" => "--numstat",
            part => part,
        });
        let mut counts = read_counts(&self.locally(&numbers, "")?);
        let mut fields = names.split(|byte| *byte == 0);
        let mut files = Vec::new();
        while let Some([letter, ..]) = fields.next() {
            let change = change_of(*letter).ok_or(Denied::Unreadable)?;
            let mut path = || fields.next().map(path_of).ok_or(Denied::Unreadable);
            let from = matches!(change, Change::Renamed | Change::Copied)
                .then(&mut path)
                .transpose()?;
            let path = path()?;
            files.push(CommittedFile {
                count: counts.remove(&path),
                path,
                from,
                change,
            });
        }
        Ok(files)
    }

    pub fn committed_diff(&self, commit: &str, file: &CommittedFile) -> Result<Diff, Denied> {
        let parent = self.parent_of(commit)?;
        let mut arguments = DIFF.to_vec();
        arguments.extend(["--find-renames", &parent, commit, "--"]);
        let paths = [Some(&file.path), file.from.as_ref()];
        let paths = paths.into_iter().flatten().map(|path| path.as_os_str());
        let arguments: Vec<_> = arguments
            .iter()
            .map(|part| OsStr::new(*part))
            .chain(paths)
            .collect();
        Ok(Diff::read(self.locally(&arguments, "")?))
    }

    /// Puts a file back as `commit` had it. The present one goes to the Trash first.
    pub fn restore_version(
        &self,
        commit: &str,
        path: &Path,
        to_trash: impl Fn(&Path) -> io::Result<()>,
    ) -> Result<(), Denied> {
        self.refuse_unclear(&[path])?;
        let place = self.top().join(path);
        if place.is_dir() && !place.is_symlink() {
            return Err(Denied::OtherRepository);
        }
        // Checked first, so nothing is moved for a version that does not exist.
        let mut version = ["ls-tree", "-z", commit, "--"].map(OsStr::new).to_vec();
        version.push(path.as_os_str());
        if self.locally(&version, "")?.is_empty() {
            return Err(Denied::Moved);
        }
        if place.symlink_metadata().is_ok() {
            to_trash(&place).map_err(|_| Denied::NotInTrash(path.to_owned()))?;
        }
        let source = format!("--source={commit}");
        self.with_paths(&["restore", &source, "--worktree"], &[path])
    }

    /// Makes a new commit that reverses `commit`, for one a server already has.
    pub fn revert(&self, commit: &str, seen: &str) -> Result<Option<String>, Denied> {
        self.refuse_moved(seen)?;
        self.refuse_unfinished()?;
        if self.parents_of(commit)?.len() > 1 {
            return Err(Denied::MergeCommit);
        }
        if let Err(denied) = self.keeping_files(&["revert", "--no-edit", commit]) {
            // Later commits changed the same lines. Nothing is left half done.
            if self.unfinished()? == Some(Unfinished::Revert) {
                self.locally(&["revert", "--abort"], "")?;
                return Err(Denied::Conflict);
            }
            return Err(denied);
        }
        self.head()
    }

    /// Makes a branch at `commit` and stays on the present one.
    pub fn add_branch(&self, name: &str, commit: &str) -> Result<(), Denied> {
        self.refuse_name(name)?;
        self.locally(&["branch", "--no-track", name, commit], "")?;
        Ok(())
    }

    /// Read from the commit itself: in a shallow clone Git hides a parent it lacks.
    pub(super) fn parents_of(&self, commit: &str) -> Result<Vec<String>, Denied> {
        let text = self.locally(&["cat-file", "commit", commit], "")?;
        let text = String::from_utf8_lossy(&text);
        let header = text.lines().take_while(|line| !line.is_empty());
        let parents = header.filter_map(|line| line.strip_prefix("parent "));
        Ok(parents.map(str::to_owned).collect())
    }

    fn parent_of(&self, commit: &str) -> Result<String, Denied> {
        let Some(parent) = self.parents_of(commit)?.into_iter().next() else {
            return self.empty_tree();
        };
        match self.locally(&["cat-file", "-e", &parent], "") {
            Ok(_) => Ok(parent),
            // Beyond the end of a shallow clone.
            Err(Failure::Refused(_)) => self.empty_tree(),
            Err(failure) => Err(failure.into()),
        }
    }
}
