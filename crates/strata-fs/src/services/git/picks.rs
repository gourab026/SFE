// SPDX-License-Identifier: MIT

//! One file's changes since the newest commit, ticked and unticked ones together.

use std::{
    collections::BTreeMap,
    ffi::{OsStr, OsString},
    fs, io,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

use strata_core::storage;

use super::{
    Change, ChangedFile, Changer, Denied, Diff, LineKind, Side,
    changes::{DIFF, path_of},
};

/// Above this, a file's ticks are not worked out line by line.
const MOST_STATES: usize = 1_000_000;
/// Larger new files get no count of their lines.
const MAX_COUNTED: u64 = 2 * 1024 * 1024;
/// Nor do any after this many, such as in a folder that should be ignored.
const MOST_COUNTED: usize = 200;

/// How many lines a file gained and lost.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Count {
    pub added: usize,
    pub removed: usize,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Picks {
    pub diff: Diff,
    /// Whether the next commit takes each removed or added line, by its number.
    /// `None` for a file without lines, and when these lines cannot describe what the
    /// next commit takes, mostly an earlier version of the file.
    pub ticked: Option<Vec<bool>>,
}

impl Changer {
    /// `known` are the ticks shown last. Where equal lines allow more than one
    /// answer, they stay as they were.
    pub fn picks(&self, file: &ChangedFile, known: Option<&[bool]>) -> Result<Picks, Denied> {
        if file.conflict {
            return Err(Denied::Conflict);
        }
        if file.ticked.is_none() && file.unticked == Some(Change::New) {
            let diff = self.diff(&file.path, Side::Unticked)?;
            let ticked = Some(vec![false; diff.choices()]);
            return Ok(Picks { diff, ticked });
        }
        let base = self.newest_tree()?;
        let mut arguments = DIFF.to_vec();
        arguments.extend(["--find-renames", &base, "--"]);
        let paths = [Some(&file.path), file.from.as_ref()];
        let paths = paths.into_iter().flatten().map(|path| path.as_os_str());
        let arguments = arguments.iter().map(|part| OsStr::new(*part)).chain(paths);
        let arguments: Vec<&OsStr> = arguments.collect();
        let mut diff = Diff::read(self.locally(&arguments, "")?);
        let next = self.stored(&file.path, Side::Unticked)?;
        if next
            .as_ref()
            .is_some_and(|next| !next.mode.starts_with("100"))
        {
            // The target of a link or the state of another repository.
            diff.binary = true;
            diff.hunks.clear();
        }
        if diff.binary {
            return Ok(Picks { diff, ticked: None });
        }
        let old = self.committed(file)?;
        let next = next.map(|next| next.content).unwrap_or_default();
        let describes = |ticks: &[bool]| {
            ticks.len() == diff.choices()
                && diff.build(&old, |number| ticks[number]).as_ref() == Some(&next)
        };
        // None and all come first: they need no search, and where equal lines allow
        // more than one answer, nothing looks half ticked.
        let [none, all] = [false, true].map(|ticked| vec![ticked; diff.choices()]);
        let mut simple = known.map(<[bool]>::to_vec).into_iter().chain([none, all]);
        let ticked = simple
            .find(|ticks| describes(ticks))
            .or_else(|| find_ticks(&diff, &old, &next).filter(|ticks| describes(ticks)));
        Ok(Picks { diff, ticked })
    }

    /// Makes the next commit take exactly the lines `ticks` names.
    pub fn pick(&self, file: &ChangedFile, seen: &Picks, ticks: &[bool]) -> Result<(), Denied> {
        let paths = self.unchanged(file, seen, ticks)?;
        if ticks.iter().all(|ticked| *ticked) {
            return self.tick(&paths);
        }
        if !ticks.contains(&true) {
            return self.untick(&paths);
        }
        self.keep(file, seen, ticks)
    }

    /// Does [`Self::pick`] for the file at `path`, which ticks made since may have
    /// turned from a new one into one Git knows.
    pub fn pick_at(&self, path: &Path, seen: &Picks, ticks: &[bool]) -> Result<(), Denied> {
        self.pick(&self.changed_file(path)?, seen, ticks)
    }

    pub fn changed_file(&self, path: &Path) -> Result<ChangedFile, Denied> {
        let mut files = self.changes()?.into_iter();
        files.find(|file| file.path == path).ok_or(Denied::Moved)
    }

    /// Takes the lines `lines` names out of the file itself. The file as it is now goes
    /// to the Trash first.
    pub fn discard_lines(
        &self,
        file: &ChangedFile,
        seen: &Picks,
        lines: &[bool],
        to_trash: impl Fn(&Path) -> io::Result<()>,
    ) -> Result<(), Denied> {
        self.unchanged(file, seen, lines)?;
        let place = self.top().join(&file.path);
        let metadata = place.symlink_metadata().map_err(|_| Denied::Moved)?;
        if !metadata.is_file() {
            return Err(Denied::WholeFileOnly);
        }
        let old = self.committed(file)?;
        let build = |keeps: &dyn Fn(usize) -> bool| seen.diff.build(&old, keeps);
        let whole = build(&|_| true).ok_or(Denied::Moved)?;
        let content = build(&|number| !lines[number]).ok_or(Denied::Moved)?;
        let is_plain = fs::read(&place).map_err(|_| Denied::Unreadable)? == whole;
        let content = if is_plain {
            content
        } else {
            self.as_in_files(&file.path, content)?
        };
        to_trash(&place).map_err(|_| Denied::NotInTrash(file.path.clone()))?;
        let is_new = [file.ticked, file.unticked].contains(&Some(Change::New));
        if is_new && content.is_empty() {
            return self.untick(&[&file.path]);
        }
        let written = storage::atomic_write(&place, &content)
            .and_then(|()| fs::set_permissions(&place, metadata.permissions()));
        written.map_err(|error| Denied::NotWritten(file.path.clone(), error.kind()))?;
        let Some(ticks) = &seen.ticked else {
            return Ok(());
        };
        let left: Vec<bool> = ticks
            .iter()
            .zip(lines)
            .map(|(ticked, gone)| *ticked && !gone)
            .collect();
        if left == *ticks {
            return Ok(());
        }
        if left.contains(&true) {
            self.keep(file, seen, &left)
        } else {
            self.untick(&[&file.path])
        }
    }

    /// How many lines each changed file gained and lost since the newest commit.
    pub fn counts(&self, files: &[ChangedFile]) -> Result<BTreeMap<PathBuf, Count>, Denied> {
        let base = self.newest_tree()?;
        let numbers = [
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--numstat",
            "--find-renames",
            "--ignore-submodules=dirty",
            "-z",
            &base,
            "--",
        ];
        let mut counts = read_counts(&self.locally(&numbers, "")?);
        let is_new = |file: &&ChangedFile| file.unticked == Some(Change::New);
        for file in files.iter().filter(is_new).take(MOST_COUNTED) {
            if let Some(added) = count_lines(&self.top().join(&file.path)) {
                let count = Count { added, removed: 0 };
                counts.entry(file.path.clone()).or_insert(count);
            }
        }
        Ok(counts)
    }

    /// The newest commit, or Git's empty tree before the first one.
    fn newest_tree(&self) -> Result<String, Denied> {
        if let Some(head) = self.head()? {
            return Ok(head);
        }
        self.empty_tree()
    }

    pub(super) fn empty_tree(&self) -> Result<String, Denied> {
        let empty = self.locally(&["hash-object", "-t", "tree", "--stdin"], "")?;
        Ok(String::from_utf8_lossy(&empty).trim().to_owned())
    }

    fn committed(&self, file: &ChangedFile) -> Result<Vec<u8>, Denied> {
        let path = file.from.as_ref().unwrap_or(&file.path);
        let stored = self.stored(path, Side::Ticked)?;
        Ok(stored.map(|stored| stored.content).unwrap_or_default())
    }

    /// The paths to tick, once the file is still as the user saw it.
    fn unchanged<'a>(
        &self,
        file: &'a ChangedFile,
        seen: &Picks,
        ticks: &[bool],
    ) -> Result<Vec<&'a Path>, Denied> {
        if seen.diff.binary || seen.diff.choices() == 0 {
            return Err(Denied::WholeFileOnly);
        }
        let now = self.picks(file, seen.ticked.as_deref())?;
        let is_same = now.ticked == seen.ticked && now.diff.has_lines_of(&seen.diff);
        if ticks.len() != seen.diff.choices() || !is_same {
            return Err(Denied::Moved);
        }
        let paths = [Some(&file.path), file.from.as_ref()];
        Ok(paths.into_iter().flatten().map(PathBuf::as_path).collect())
    }

    fn keep(&self, file: &ChangedFile, seen: &Picks, ticks: &[bool]) -> Result<(), Denied> {
        let path = &file.path;
        let is_new = self.stored(path, Side::Unticked)?.is_none();
        if is_new && file.unticked == Some(Change::New) {
            let lines = (0..ticks.len()).filter(|number| ticks[*number]).collect();
            return self.move_lines(path, Side::Unticked, &seen.diff, &lines);
        }
        let old = self.committed(file)?;
        let content = seen.diff.build(&old, |number| ticks[number]);
        self.store_text(path, content.ok_or(Denied::Moved)?)
    }

    /// Turns text as Git keeps it into what belongs in the file, such as with other
    /// line endings.
    fn as_in_files(&self, path: &Path, content: Vec<u8>) -> Result<Vec<u8>, Denied> {
        let id = self.locally(&["hash-object", "-w", "--stdin"], content)?;
        let id = String::from_utf8_lossy(&id).trim().to_owned();
        let mut option = OsString::from("--path=");
        option.push(path);
        let mut arguments = ["cat-file", "--filters"].map(OsStr::new).to_vec();
        arguments.extend([option.as_os_str(), OsStr::new(&id)]);
        Ok(self.locally(&arguments, "")?)
    }
}

/// One line of the diff in order, or of the text around the hunks.
#[derive(Clone, Copy)]
enum Step<'a> {
    Fixed(&'a [u8]),
    Choice(LineKind, &'a [u8]),
}

/// Which lines have to be ticked so that `old` becomes `next`. Follows every way to
/// read `next` along the diff at once and then goes back along one that fits.
fn find_ticks(diff: &Diff, old: &[u8], next: &[u8]) -> Option<Vec<bool>> {
    let old: Vec<&[u8]> = lines(old).collect();
    let next: Vec<&[u8]> = lines(next).collect();
    let steps = steps(diff, &old)?;
    let mut reached: Vec<Vec<usize>> = vec![vec![0]];
    let mut states = 1;
    for step in &steps {
        let mut places = Vec::new();
        for place in reached.last()? {
            let (Step::Fixed(text) | Step::Choice(_, text)) = step;
            if matches!(step, Step::Choice(..)) && places.last() != Some(place) {
                places.push(*place);
            }
            if next.get(*place) == Some(text) {
                places.push(place + 1);
            }
        }
        states += places.len();
        if places.is_empty() || states > MOST_STATES {
            return None;
        }
        reached.push(places);
    }
    let mut place = next.len();
    if !reached.last()?.contains(&place) {
        return None;
    }
    let mut ticks = Vec::new();
    for (step, before) in steps.iter().zip(&reached).rev() {
        let (Step::Fixed(text) | Step::Choice(_, text)) = step;
        let was_there =
            place > 0 && next[place - 1] == *text && before.binary_search(&(place - 1)).is_ok();
        if let Step::Choice(kind, _) = step {
            ticks.push(was_there == (*kind == LineKind::Added));
        }
        place -= usize::from(was_there);
    }
    ticks.reverse();
    Some(ticks)
}

fn steps<'a>(diff: &'a Diff, old: &[&'a [u8]]) -> Option<Vec<Step<'a>>> {
    let mut steps = Vec::new();
    let mut at = 0;
    for hunk in &diff.hunks {
        steps.extend(old.get(at..hunk.before)?.iter().copied().map(Step::Fixed));
        at = hunk.before;
        for line in &hunk.lines {
            let text = without_break(&line.text);
            at += usize::from(line.kind != LineKind::Added);
            steps.push(match line.kind {
                LineKind::Same => Step::Fixed(text),
                kind => Step::Choice(kind, text),
            });
        }
    }
    steps.extend(old.get(at..)?.iter().copied().map(Step::Fixed));
    Some(steps)
}

/// The last line of a text can lack its break, and gets one when others follow.
fn lines(text: &[u8]) -> impl Iterator<Item = &[u8]> {
    text.split_inclusive(|byte| *byte == b'\n')
        .map(without_break)
}

fn without_break(line: &[u8]) -> &[u8] {
    line.strip_suffix(b"\n").unwrap_or(line)
}

/// Reads `10<tab>2<tab>path`, where a rename leaves the path empty and names both
/// after it. A picture has `-` for both numbers.
pub(super) fn read_counts(output: &[u8]) -> BTreeMap<PathBuf, Count> {
    let mut records = output.split(|byte| *byte == 0);
    let mut counts = BTreeMap::new();
    while let Some(record) = records.next().filter(|record| !record.is_empty()) {
        let mut fields = record.splitn(3, |byte| *byte == b'\t');
        let mut number = || {
            let number = fields
                .next()
                .and_then(|field| std::str::from_utf8(field).ok());
            number.and_then(|number| number.parse().ok())
        };
        let count = number().zip(number());
        let path = match fields.next() {
            Some(b"") => {
                records.next();
                records.next()
            }
            path => path,
        };
        if let (Some((added, removed)), Some(path)) = (count, path) {
            counts.insert(path_of(path), Count { added, removed });
        }
    }
    counts
}

fn count_lines(file: &Path) -> Option<usize> {
    if file.as_os_str().as_bytes().ends_with(b"/") || file.is_symlink() {
        return None;
    }
    let text = storage::read_untrusted(file, MAX_COUNTED).ok()?;
    (!text.contains(&0)).then(|| lines(&text).count())
}
