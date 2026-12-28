// SPDX-License-Identifier: MIT

//! Which files changed, and which of those changes the next commit takes. The ticks
//! are Git's own list, the index, so a terminal shows the same.

use std::{
    collections::BTreeSet,
    ffi::OsStr,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

use super::{Changer, Denied, Diff, Failure};

pub(super) const DIFF: [&str; 9] = [
    "diff",
    "--no-ext-diff",
    "--no-textconv",
    "--no-color",
    "--full-index",
    "--submodule=short",
    "--src-prefix=a/",
    "--dst-prefix=b/",
    "--unified=3",
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Change {
    New,
    Modified,
    Deleted,
    Renamed,
    Copied,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChangedFile {
    /// Inside the repository. Ends with `/` for a new folder.
    pub path: PathBuf,
    /// The name before a rename or copy.
    pub from: Option<PathBuf>,
    /// What the next commit takes. Both can be set for one file.
    pub ticked: Option<Change>,
    pub unticked: Option<Change>,
    pub conflict: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Side {
    Ticked,
    Unticked,
}

pub(super) struct Stored {
    pub(super) mode: String,
    pub(super) content: Vec<u8>,
}

impl Changer {
    pub fn changes(&self) -> Result<Vec<ChangedFile>, Denied> {
        let output = self.locally(
            &[
                "--no-optional-locks",
                "status",
                "--porcelain=v2",
                "-z",
                "--find-renames",
                "--untracked-files=normal",
                "--ignore-submodules=dirty",
            ],
            "",
        )?;
        Ok(read_status(&output))
    }

    /// Takes all changes of `paths` into the next commit.
    pub fn tick(&self, paths: &[&Path]) -> Result<(), Denied> {
        self.refuse_unclear(paths)?;
        self.with_paths(&["add", "--all"], paths)
    }

    /// Leaves `paths` out of the next commit. Files themselves do not change.
    pub fn untick(&self, paths: &[&Path]) -> Result<(), Denied> {
        self.refuse_unclear(paths)?;
        self.with_paths(&["reset", "--quiet"], paths)
    }

    pub fn diff(&self, path: &Path, side: Side) -> Result<Diff, Denied> {
        let mut arguments: Vec<&OsStr> = DIFF.iter().map(OsStr::new).collect();
        if side == Side::Ticked {
            arguments.push(OsStr::new("--cached"));
        }
        let own = Path::new(".").join(path);
        if side == Side::Unticked && self.stored(path, Side::Unticked)?.is_none() {
            arguments.extend(["--no-index", "--", "/dev/null"].map(OsStr::new));
            arguments.push(own.as_os_str());
        } else {
            arguments.extend([OsStr::new("--"), path.as_os_str()]);
        }
        match self.locally(&arguments, "") {
            Ok(output) => Ok(Diff::read(output)),
            // With `--no-index`, 1 says that the two differ.
            Err(Failure::Refused(refusal)) if refusal.code == Some(1) => {
                Ok(Diff::read(refusal.output))
            }
            Err(failure) => Err(failure.into()),
        }
    }

    /// Ticks or unticks single lines. `diff` is what the user saw on the side the
    /// lines leave: unticked lines get ticked, and the other way round.
    pub fn move_lines(
        &self,
        path: &Path,
        side: Side,
        diff: &Diff,
        lines: &BTreeSet<usize>,
    ) -> Result<(), Denied> {
        self.refuse_unclear(&[path])?;
        if !self.diff(path, side)?.has_lines_of(diff) {
            return Err(Denied::Moved);
        }
        if (0..diff.choices()).all(|number| lines.contains(&number)) {
            return match side {
                Side::Unticked => self.tick(&[path]),
                Side::Ticked => self.untick(&[path]),
            };
        }
        let ticked = |number| lines.contains(&number) == (side == Side::Unticked);
        if side == Side::Unticked && self.stored(path, side)?.is_none() {
            return self.tick_lines_of_new(path, diff, ticked);
        }
        self.store_lines(path, side, diff, ticked)
    }

    /// Git has to know the file first, or its content would skip the conversions Git
    /// makes, such as those of line endings.
    fn tick_lines_of_new(
        &self,
        path: &Path,
        seen: &Diff,
        ticked: impl Fn(usize) -> bool,
    ) -> Result<(), Denied> {
        let metadata = self.top().join(path).symlink_metadata();
        if !metadata.map_err(|_| Denied::Moved)?.is_file() {
            return Err(Denied::WholeFileOnly);
        }
        self.with_paths(&["add", "--intent-to-add"], &[path])?;
        let diff = self.diff(path, Side::Unticked)?;
        if diff.choices() != seen.choices() {
            return Err(Denied::Moved);
        }
        self.store_lines(path, Side::Unticked, &diff, ticked)
    }

    fn store_lines(
        &self,
        path: &Path,
        side: Side,
        diff: &Diff,
        ticked: impl Fn(usize) -> bool,
    ) -> Result<(), Denied> {
        let start = self.stored(path, side)?;
        let old = start.map(|start| start.content).unwrap_or_default();
        self.store_text(path, diff.build(&old, ticked).ok_or(Denied::Moved)?)
    }

    /// Makes `content` what the next commit takes for `path`.
    pub(super) fn store_text(&self, path: &Path, content: Vec<u8>) -> Result<(), Denied> {
        let known = match self.stored(path, Side::Unticked)? {
            Some(known) => Some(known),
            None => self.stored(path, Side::Ticked)?,
        };
        let mode = known.ok_or(Denied::Moved)?.mode;
        if !mode.starts_with("100") {
            return Err(Denied::WholeFileOnly);
        }
        self.store(path, &mode, content)
    }

    /// The content a side's diff starts from: the next commit's for unticked changes,
    /// the newest commit's for ticked ones.
    pub(super) fn stored(&self, path: &Path, side: Side) -> Result<Option<Stored>, Denied> {
        let listed = match side {
            Side::Unticked => self.locally(&with_path(&["ls-files", "--stage", "-z"], path), "")?,
            Side::Ticked if self.head()?.is_none() => return Ok(None),
            Side::Ticked => self.locally(&with_path(&["ls-tree", "-z", "HEAD"], path), "")?,
        };
        let Some(end) = listed.iter().position(|byte| *byte == b'\t') else {
            return Ok(None);
        };
        // `mode id stage` in the index, `mode type id` in a commit.
        let entry = String::from_utf8_lossy(&listed[..end]).into_owned();
        let fields: Vec<&str> = entry.split(' ').collect();
        let place = if side == Side::Unticked { 1 } else { 2 };
        let (Some(mode), Some(id)) = (fields.first(), fields.get(place)) else {
            return Err(Denied::Unreadable);
        };
        let mode = (*mode).to_owned();
        let content = if mode.starts_with("100") {
            self.locally(&["cat-file", "blob", *id], "")?
        } else {
            Vec::new()
        };
        Ok(Some(Stored { mode, content }))
    }

    fn store(&self, path: &Path, mode: &str, content: Vec<u8>) -> Result<(), Denied> {
        let id = self.locally(&["hash-object", "-w", "--stdin"], content)?;
        let mut entry = format!("{mode} {} 0\t", String::from_utf8_lossy(&id).trim()).into_bytes();
        entry.extend_from_slice(path.as_os_str().as_bytes());
        entry.push(0);
        self.locally(&["update-index", "-z", "--index-info"], entry)?;
        Ok(())
    }

    /// Ticking a conflict would mark it as solved, and ticking another repository
    /// would only store a link to it.
    pub(super) fn refuse_unclear(&self, paths: &[&Path]) -> Result<(), Denied> {
        let conflicts = self.locally(&["diff", "--name-only", "--diff-filter=U", "-z"], "")?;
        let is_in_conflict = |path: &Path| {
            conflicts.split(|byte| *byte == 0).any(|name| {
                !name.is_empty() && Path::new(OsStr::from_bytes(name)).starts_with(path)
            })
        };
        if paths.iter().any(|path| is_in_conflict(path)) {
            return Err(Denied::Conflict);
        }
        if self.holds_repository(paths)? {
            return Err(Denied::OtherRepository);
        }
        Ok(())
    }

    /// Whether a new folder among `paths` is another repository or has one inside.
    fn holds_repository(&self, paths: &[&Path]) -> Result<bool, Denied> {
        let is_folder = |path: &&&Path| path.as_os_str().as_bytes().ends_with(b"/");
        let folders: Vec<&Path> = paths.iter().filter(is_folder).copied().collect();
        if folders.is_empty() {
            return Ok(false);
        }
        let mut list = ["ls-files", "--others", "--exclude-standard", "-z", "--"]
            .map(OsStr::new)
            .to_vec();
        list.extend(folders.iter().map(|folder| folder.as_os_str()));
        // Git lists files one by one, and only another repository as a folder.
        let found = self.locally(&list, "")?;
        Ok(found
            .split(|byte| *byte == 0)
            .any(|name| name.ends_with(b"/")))
    }

    pub(super) fn with_paths(&self, command: &[&str], paths: &[&Path]) -> Result<(), Denied> {
        // Without any path, Git would take the whole repository.
        if paths.is_empty() {
            return Ok(());
        }
        let mut arguments = command.to_vec();
        arguments.extend(["--pathspec-from-file=-", "--pathspec-file-nul"]);
        let mut input = Vec::new();
        for path in paths {
            input.extend_from_slice(path.as_os_str().as_bytes());
            input.push(0);
        }
        self.locally(&arguments, input)?;
        Ok(())
    }
}

fn with_path<'a>(command: &[&'a str], path: &'a Path) -> Vec<&'a OsStr> {
    let mut arguments: Vec<&OsStr> = command.iter().map(|part| OsStr::new(*part)).collect();
    arguments.extend([OsStr::new("--"), path.as_os_str()]);
    arguments
}

fn read_status(output: &[u8]) -> Vec<ChangedFile> {
    let mut records = output.split(|byte| *byte == 0);
    let mut files = Vec::new();
    while let Some(record) = records.next() {
        let fields = match record.first() {
            Some(b'1') => 9,
            Some(b'2') => 10,
            Some(b'u') => 11,
            Some(b'?') => 2,
            _ => continue,
        };
        let parts: Vec<&[u8]> = record.splitn(fields, |byte| *byte == b' ').collect();
        let from = (fields == 10)
            .then(|| records.next())
            .flatten()
            .map(path_of);
        let (Some(name), true) = (parts.last(), parts.len() == fields) else {
            continue;
        };
        let (ticked, unticked) = match parts[1] {
            _ if fields == 2 => (None, Some(Change::New)),
            [ticked, unticked] => (change_of(*ticked), change_of(*unticked)),
            _ => (None, None),
        };
        files.push(ChangedFile {
            path: path_of(name),
            from,
            ticked,
            unticked,
            conflict: fields == 11,
        });
    }
    files
}

pub(super) fn path_of(name: &[u8]) -> PathBuf {
    PathBuf::from(OsStr::from_bytes(name))
}

pub(super) fn change_of(letter: u8) -> Option<Change> {
    match letter {
        b'M' | b'T' => Some(Change::Modified),
        b'A' => Some(Change::New),
        b'D' => Some(Change::Deleted),
        b'R' => Some(Change::Renamed),
        b'C' => Some(Change::Copied),
        _ => None,
    }
}
