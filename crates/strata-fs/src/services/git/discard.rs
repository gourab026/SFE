// SPDX-License-Identifier: MIT

//! Throws away changes. The edited file goes to the Trash first, so this can be
//! taken back even though Git never knew that content.

use std::{
    io,
    path::{Path, PathBuf},
};

use super::{Change, ChangedFile, Changer, Denied};

impl Changer {
    /// Puts `files` back as the newest commit has them. `files` is what the user saw,
    /// and `to_trash` moves one item to the Trash. A file that cannot be moved there
    /// stays as it is, and so do those after it.
    pub fn discard(
        &self,
        files: &[ChangedFile],
        to_trash: impl Fn(&Path) -> io::Result<()>,
    ) -> Result<(), Denied> {
        let now = self.changes()?;
        if !files.iter().all(|file| now.contains(file)) {
            return Err(Denied::Moved);
        }
        let paths: Vec<&Path> = files.iter().map(|file| file.path.as_path()).collect();
        self.refuse_unclear(&paths)?;
        if files.iter().any(|file| self.is_submodule(file)) {
            return Err(Denied::OtherRepository);
        }
        let mut moved: Vec<&ChangedFile> = Vec::new();
        let mut failed = None;
        for file in files {
            let place = self.top().join(&file.path);
            if place.symlink_metadata().is_ok() && to_trash(&place).is_err() {
                failed = Some(file.path.clone());
                break;
            }
            moved.push(file);
        }
        self.put_back(&moved)?;
        failed.map_or(Ok(()), |path| Err(Denied::NotInTrash(path)))
    }

    /// Git knows a folder only as another repository, whose files are not ours to move.
    fn is_submodule(&self, file: &ChangedFile) -> bool {
        !is_untracked(file) && self.top().join(&file.path).is_dir()
    }

    fn put_back(&self, files: &[&ChangedFile]) -> Result<(), Denied> {
        let known = files.iter().filter(|file| !is_untracked(file));
        let paths: Vec<&Path> = known
            .flat_map(|file| [Some(&file.path), file.from.as_ref()])
            .flatten()
            .map(PathBuf::as_path)
            .collect();
        if self.head()?.is_none() {
            return self.with_paths(&["reset", "--quiet"], &paths);
        }
        let restore = ["restore", "--source=HEAD", "--staged", "--worktree"];
        self.with_paths(&restore, &paths)
    }
}

fn is_untracked(file: &ChangedFile) -> bool {
    file.ticked.is_none() && file.unticked == Some(Change::New)
}
