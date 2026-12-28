// SPDX-License-Identifier: MIT

//! Solves the conflicts of a merge, ends it or calls it off.

use std::{
    collections::BTreeMap,
    ffi::OsStr,
    fs, io,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

use strata_core::storage;

use super::{Changer, Denied, HistoryEntry};

const MAX_TEXT: u64 = 8 * 1024 * 1024;

/// Something Git has begun and waits to be finished.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Unfinished {
    Merge,
    Rebase,
    CherryPick,
    Revert,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConflictFile {
    pub path: PathBuf,
    pub solved: bool,
    /// Whether my version still has the file.
    pub mine: bool,
    pub theirs: bool,
}

/// A merge that waits for its conflicts to be solved.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Merging {
    /// The commit that comes in.
    pub theirs: HistoryEntry,
    /// Each file with the conflicts it has left. `None` where only one version of the
    /// whole file can be taken.
    pub files: Vec<(ConflictFile, Option<usize>)>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Version {
    Mine,
    Theirs,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Choice {
    /// Not decided yet.
    Open,
    Mine,
    Theirs,
    /// Mine first, then theirs.
    Both,
    /// What the user wrote instead.
    Own(Vec<u8>),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Piece {
    /// Text without a conflict, with its line breaks, as in the other fields.
    Same(Vec<u8>),
    Conflict {
        mine: Vec<u8>,
        /// What both started from, when Git noted it.
        base: Option<Vec<u8>>,
        theirs: Vec<u8>,
        /// All of it with the marks, to write back while undecided.
        marked: Vec<u8>,
    },
}

/// A file with conflicts as the user saw it.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Conflicted {
    pub pieces: Vec<Piece>,
    seen: Vec<u8>,
}

impl Changer {
    pub fn unfinished(&self) -> Result<Option<Unfinished>, Denied> {
        let folder = self.locally(&["rev-parse", "--absolute-git-dir"], "")?;
        let folder = Path::new(OsStr::from_bytes(folder.trim_ascii_end())).to_owned();
        // A rebase also leaves the marks of a cherry-pick.
        let marks = [
            ("rebase-merge", Unfinished::Rebase),
            ("rebase-apply", Unfinished::Rebase),
            ("MERGE_HEAD", Unfinished::Merge),
            ("CHERRY_PICK_HEAD", Unfinished::CherryPick),
            ("REVERT_HEAD", Unfinished::Revert),
        ];
        let found = marks
            .into_iter()
            .find(|(name, _)| folder.join(name).symlink_metadata().is_ok());
        Ok(found.map(|(_, unfinished)| unfinished))
    }

    pub(super) fn refuse_unfinished(&self) -> Result<(), Denied> {
        self.unfinished()?
            .map_or(Ok(()), |found| Err(Denied::Unfinished(found)))
    }

    pub fn merging(&self) -> Result<Merging, Denied> {
        self.need_merge()?;
        let files = self.conflict_files()?.into_iter().map(|file| {
            let left = self.left_in(&file);
            (file, left)
        });
        Ok(Merging {
            files: files.collect(),
            theirs: self.entry("MERGE_HEAD")?,
        })
    }

    fn left_in(&self, file: &ConflictFile) -> Option<usize> {
        if file.solved {
            return Some(0);
        }
        if !(file.mine && file.theirs) {
            return None;
        }
        let pieces = read_pieces(&self.read_text(&file.path).ok()?)?;
        Some(count(&pieces))
    }

    /// Every file that had a conflict in this merge.
    pub fn conflict_files(&self) -> Result<Vec<ConflictFile>, Denied> {
        let mut files = BTreeMap::new();
        for (list, solved) in [("--resolve-undo", true), ("--unmerged", false)] {
            let listing = self.locally(&["ls-files", "-z", list], "")?;
            for (path, stage) in listing.split(|byte| *byte == 0).filter_map(read_stage) {
                let file = files.entry(path.clone()).or_insert(ConflictFile {
                    path,
                    solved,
                    mine: false,
                    theirs: false,
                });
                file.solved = solved;
                file.mine |= stage == b'2';
                file.theirs |= stage == b'3';
            }
        }
        Ok(files.into_values().collect())
    }

    /// The conflicts in one file. [`Denied::WholeFileOnly`] when it has none that can
    /// be decided one by one, such as in a picture.
    pub fn conflicts_in(&self, path: &Path) -> Result<Conflicted, Denied> {
        let file = self.in_conflict(path)?;
        if !(file.mine && file.theirs) {
            return Err(Denied::WholeFileOnly);
        }
        let seen = self.read_text(path)?;
        let pieces = read_pieces(&seen).ok_or(Denied::WholeFileOnly)?;
        Ok(Conflicted { pieces, seen })
    }

    /// Writes the decided conflicts into the file, one of `choices` for each. The file
    /// counts as solved once none is open.
    pub fn solve(
        &self,
        path: &Path,
        conflicted: &Conflicted,
        choices: &[Choice],
    ) -> Result<(), Denied> {
        self.in_conflict(path)?;
        if self.read_text(path)? != conflicted.seen {
            return Err(Denied::Moved);
        }
        let text = conflicted.with(choices).ok_or(Denied::Moved)?;
        storage::atomic_write_config(&self.place(path)?, &text)
            .map_err(|error| Denied::NotWritten(path.to_owned(), error.kind()))?;
        if choices.contains(&Choice::Open) {
            return Ok(());
        }
        self.with_paths(&["add"], &[path])
    }

    /// Takes one version of the whole file. The present one goes to the Trash first.
    pub fn take(
        &self,
        path: &Path,
        version: Version,
        to_trash: impl Fn(&Path) -> io::Result<()>,
    ) -> Result<(), Denied> {
        let file = self.in_conflict(path)?;
        let place = self.place(path)?;
        match place.symlink_metadata() {
            Ok(found) if found.is_dir() => return Err(Denied::OtherRepository),
            Ok(_) => to_trash(&place).map_err(|_| Denied::NotInTrash(path.to_owned()))?,
            Err(_) => {}
        }
        let (exists, option) = match version {
            Version::Mine => (file.mine, "--ours"),
            Version::Theirs => (file.theirs, "--theirs"),
        };
        if !exists {
            return self.with_paths(&["rm", "--cached", "--quiet"], &[path]);
        }
        self.with_paths(&["checkout", "--quiet", option], &[path])?;
        self.with_paths(&["add"], &[path])
    }

    /// Counts a file as solved after the user edited or deleted it elsewhere.
    pub fn mark_solved(&self, path: &Path) -> Result<(), Denied> {
        self.in_conflict(path)?;
        match self.read_text(path) {
            Ok(text) if has_marks(&text) => return Err(Denied::Conflict),
            Ok(_) | Err(Denied::WholeFileOnly) => {}
            Err(denied) => return Err(denied),
        }
        if self.top().join(path).symlink_metadata().is_err() {
            return self.with_paths(&["rm", "--cached", "--quiet"], &[path]);
        }
        self.with_paths(&["add"], &[path])
    }

    /// Brings back the conflicts of a solved file. The present one goes to the Trash
    /// first.
    pub fn reopen(
        &self,
        path: &Path,
        to_trash: impl Fn(&Path) -> io::Result<()>,
    ) -> Result<(), Denied> {
        self.need_merge()?;
        let mut files = self.conflict_files()?.into_iter();
        let file = files.find(|file| file.path == path && file.solved);
        let file = file.ok_or(Denied::Moved)?;
        let place = self.place(path)?;
        match place.symlink_metadata() {
            Ok(found) if found.is_dir() => return Err(Denied::OtherRepository),
            Ok(_) => to_trash(&place).map_err(|_| Denied::NotInTrash(path.to_owned()))?,
            Err(_) => {}
        }
        if file.mine && file.theirs {
            return self.with_paths(&["checkout", "--quiet", "--merge"], &[path]);
        }
        let mut unresolve = ["update-index", "--unresolve", "--"]
            .map(OsStr::new)
            .to_vec();
        unresolve.push(path.as_os_str());
        self.locally(&unresolve, "")?;
        let option = if file.mine { "--ours" } else { "--theirs" };
        self.with_paths(&["checkout", "--quiet", option], &[path])
    }

    pub fn complete_merge(&self, seen: &str) -> Result<Option<String>, Denied> {
        self.refuse_moved(seen)?;
        self.need_merge()?;
        if self.conflict_files()?.iter().any(|file| !file.solved) {
            return Err(Denied::Conflict);
        }
        // Git lists the conflicts as comments in the message it prepared.
        let commit = ["commit", "--quiet", "--no-edit", "--cleanup=strip"];
        self.locally(&commit, "")?;
        self.head()
    }

    /// Goes back to before the merge. What was solved so far is lost.
    pub fn cancel_merge(&self) -> Result<(), Denied> {
        self.need_merge()?;
        self.locally(&["merge", "--abort"], "")?;
        Ok(())
    }

    /// In a rebase, mine and theirs are the other way round.
    fn need_merge(&self) -> Result<(), Denied> {
        match self.unfinished()? {
            Some(Unfinished::Merge) => Ok(()),
            Some(other) => Err(Denied::Unfinished(other)),
            None => Err(Denied::Moved),
        }
    }

    fn in_conflict(&self, path: &Path) -> Result<ConflictFile, Denied> {
        self.need_merge()?;
        let mut files = self.conflict_files()?.into_iter();
        let file = files.find(|file| file.path == path && !file.solved);
        file.ok_or(Denied::Moved)
    }

    /// Where `path` lies, unless something else took the place of a folder on the way. A
    /// link could lead out of the repository, and Git would remove a file.
    pub(super) fn place(&self, path: &Path) -> Result<PathBuf, Denied> {
        let mut folder = PathBuf::new();
        for part in path.parent().into_iter().flat_map(Path::components) {
            folder.push(part);
            let found = self.top().join(&folder).symlink_metadata();
            if found.is_ok_and(|found| !found.is_dir()) {
                return Err(Denied::WouldOverwrite(vec![folder]));
            }
        }
        Ok(self.top().join(path))
    }

    /// Empty when the file is gone.
    fn read_text(&self, path: &Path) -> Result<Vec<u8>, Denied> {
        let place = self.place(path)?;
        let found = match place.symlink_metadata() {
            Ok(found) => found,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(_) => return Err(Denied::Unreadable),
        };
        if !found.is_file() || found.len() > MAX_TEXT {
            return Err(Denied::WholeFileOnly);
        }
        let text = fs::read(&place).map_err(|_| Denied::Unreadable)?;
        if text.contains(&0) {
            return Err(Denied::WholeFileOnly);
        }
        Ok(text)
    }
}

impl Conflicted {
    /// How many conflicts are left.
    pub fn count(&self) -> usize {
        count(&self.pieces)
    }

    /// The file with `choices` applied, `None` when there is not one for each conflict.
    pub fn with(&self, choices: &[Choice]) -> Option<Vec<u8>> {
        if choices.len() != self.count() {
            return None;
        }
        let mut choices = choices.iter();
        let mut text = Vec::new();
        for piece in &self.pieces {
            let (mine, theirs, marked) = match piece {
                Piece::Same(same) => {
                    text.extend_from_slice(same);
                    continue;
                }
                Piece::Conflict {
                    mine,
                    theirs,
                    marked,
                    ..
                } => (mine, theirs, marked),
            };
            match choices.next()? {
                Choice::Open => text.extend_from_slice(marked),
                Choice::Mine => text.extend_from_slice(mine),
                Choice::Theirs => text.extend_from_slice(theirs),
                Choice::Both => text.extend(mine.iter().chain(theirs)),
                Choice::Own(own) => text.extend_from_slice(own),
            }
        }
        Some(text)
    }
}

fn count(pieces: &[Piece]) -> usize {
    let conflicts = pieces.iter();
    conflicts
        .filter(|piece| matches!(piece, Piece::Conflict { .. }))
        .count()
}

/// Reads `100644 <id> 2<tab>path`.
fn read_stage(record: &[u8]) -> Option<(PathBuf, u8)> {
    let tab = record.iter().position(|byte| *byte == b'\t')?;
    let stage = *record[..tab].last()?;
    let path = PathBuf::from(OsStr::from_bytes(&record[tab + 1..]));
    Some((path, stage))
}

fn is_mark(line: &[u8], mark: u8) -> bool {
    let line = line.strip_suffix(b"\n").unwrap_or(line);
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    let is_marked = line.len() >= 7 && line[..7].iter().all(|byte| *byte == mark);
    is_marked && line.get(7).is_none_or(|next| *next == b' ')
}

fn has_marks(text: &[u8]) -> bool {
    let mut lines = text.split_inclusive(|byte| *byte == b'\n');
    lines.any(|line| is_mark(line, b'<') || is_mark(line, b'>'))
}

#[derive(Default)]
struct Open {
    mine: Vec<u8>,
    base: Option<Vec<u8>>,
    theirs: Option<Vec<u8>>,
    marked: Vec<u8>,
}

/// `None` when the marks do not fit together, for example because the file is about
/// conflicts and shows some itself.
fn read_pieces(text: &[u8]) -> Option<Vec<Piece>> {
    let mut pieces = Vec::new();
    let mut same = Vec::new();
    let mut open: Option<Open> = None;
    for line in text.split_inclusive(|byte| *byte == b'\n') {
        let Some(mut conflict) = open.take() else {
            if is_mark(line, b'<') {
                if !same.is_empty() {
                    pieces.push(Piece::Same(std::mem::take(&mut same)));
                }
                open = Some(Open {
                    marked: line.to_vec(),
                    ..Open::default()
                });
            } else {
                same.extend_from_slice(line);
            }
            continue;
        };
        conflict.marked.extend_from_slice(line);
        if is_mark(line, b'>') {
            pieces.push(Piece::Conflict {
                mine: conflict.mine,
                base: conflict.base,
                theirs: conflict.theirs?,
                marked: conflict.marked,
            });
            continue;
        }
        conflict.add(line)?;
        open = Some(conflict);
    }
    if open.is_some() {
        return None;
    }
    if !same.is_empty() {
        pieces.push(Piece::Same(same));
    }
    Some(pieces)
}

impl Open {
    fn add(&mut self, line: &[u8]) -> Option<()> {
        if is_mark(line, b'<') {
            return None;
        }
        if is_mark(line, b'|') {
            let is_first = self.base.is_none() && self.theirs.is_none();
            self.base = is_first.then(Vec::new);
            return is_first.then_some(());
        }
        if is_mark(line, b'=') {
            let is_first = self.theirs.is_none();
            self.theirs = is_first.then(Vec::new);
            return is_first.then_some(());
        }
        let part = self.theirs.as_mut().or(self.base.as_mut());
        part.unwrap_or(&mut self.mine).extend_from_slice(line);
        Some(())
    }
}
