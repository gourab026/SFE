// SPDX-License-Identifier: MIT

//! Throws away changes. The edited file goes to the Trash first, so this can be
//! taken back even though Git never knew that content.

use std::{collections::BTreeSet, io, path::Path};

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
        let mut tried: Vec<&ChangedFile> = Vec::new();
        let mut failed = None;
        for file in files {
            // Without a way there, nothing at that place is part of this repository.
            let place = self.place(&file.path).ok();
            let present = place.filter(|place| place.symlink_metadata().is_ok());
            if present.is_some_and(|place| to_trash(&place).is_err()) {
                failed = Some(file.path.clone());
                break;
            }
            tried.push(file);
        }
        // Only now, since what was in the way may have gone to the Trash too.
        let mut in_the_way = BTreeSet::new();
        tried.retain(|file| match self.place(&file.path) {
            Err(Denied::WouldOverwrite(paths)) => {
                in_the_way.extend(paths);
                false
            }
            _ => true,
        });
        self.put_back(&tried)?;
        if let Some(path) = failed {
            return Err(Denied::NotInTrash(path));
        }
        if in_the_way.is_empty() {
            Ok(())
        } else {
            Err(Denied::WouldOverwrite(in_the_way.into_iter().collect()))
        }
    }

    /// Git knows a folder only as another repository, whose files are not ours to move.
    fn is_submodule(&self, file: &ChangedFile) -> bool {
        !is_untracked(file) && self.top().join(&file.path).is_dir()
    }

    fn put_back(&self, files: &[&ChangedFile]) -> Result<(), Denied> {
        let known: Vec<&&ChangedFile> = files.iter().filter(|file| !is_untracked(file)).collect();
        let mut paths: Vec<&Path> = known.iter().map(|file| file.path.as_path()).collect();
        if self.head()?.is_none() {
            return self.with_paths(&["reset", "--quiet"], &paths);
        }
        let old_names = known.iter().filter(|file| was_renamed(file));
        let old_names = old_names.filter_map(|file| file.from.as_deref());
        // A new file with the old name was never in the Trash, so it stays.
        let (free, taken): (Vec<&Path>, Vec<&Path>) =
            old_names.partition(|path| self.is_free(path));
        paths.extend(free);
        self.with_paths(&["restore", "--source=HEAD", "--staged"], &taken)?;
        let restore = ["restore", "--source=HEAD", "--staged", "--worktree"];
        self.with_paths(&restore, &paths)
    }

    fn is_free(&self, path: &Path) -> bool {
        let place = self.place(path);
        place.is_ok_and(|place| place.symlink_metadata().is_err())
    }
}

/// A copy also names where it came from, but that file did not change.
fn was_renamed(file: &ChangedFile) -> bool {
    [file.ticked, file.unticked].contains(&Some(Change::Renamed))
}

fn is_untracked(file: &ChangedFile) -> bool {
    file.ticked.is_none() && file.unticked == Some(Change::New)
}
