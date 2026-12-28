// SPDX-License-Identifier: MIT

//! Commits of the repository or of one file, read page by page.

use std::{
    ffi::{OsStr, OsString},
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

use super::{Changer, Denied};

const FIELDS: &str = "--format=%H%x00%P%x00%an%x00%at%x00%D%x00%s";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HistoryEntry {
    pub id: String,
    pub parents: Vec<String>,
    pub author: String,
    /// Seconds since 1970.
    pub written: i64,
    /// Branches and tags at this commit, as Git names them.
    pub names: Vec<String>,
    pub subject: String,
    /// In a file's history, the name the file had in this commit.
    pub path: Option<PathBuf>,
}

const LOG: [&str; 8] = [
    "log",
    "-z",
    "--no-color",
    "--no-show-signature",
    "--no-ext-diff",
    "--date-order",
    "--decorate=short",
    FIELDS,
];

impl Changer {
    /// The one commit `name` stands for.
    pub(super) fn entry(&self, name: &str) -> Result<HistoryEntry, Denied> {
        let mut arguments = LOG.to_vec();
        arguments.extend(["--max-count=1", name, "--"]);
        let output = self.locally(&arguments, "")?;
        let entry = read(&output).and_then(|mut entries| entries.pop());
        entry.ok_or(Denied::Unreadable)
    }

    /// The commits `range` stands for, newest first and at most `count`.
    pub(super) fn entries(
        &self,
        range: &[&str],
        count: usize,
    ) -> Result<Vec<HistoryEntry>, Denied> {
        let count = format!("--max-count={count}");
        let mut arguments = LOG.to_vec();
        arguments.push(&count);
        arguments.extend(range);
        arguments.push("--");
        read(&self.locally(&arguments, "")?).ok_or(Denied::Unreadable)
    }

    /// `count` commits after the newest `skip`, newest first. With `file`, only those
    /// that changed it, also under its earlier names.
    pub fn history(
        &self,
        file: Option<&Path>,
        skip: usize,
        count: usize,
    ) -> Result<Vec<HistoryEntry>, Denied> {
        if self.head()?.is_none() {
            return Ok(Vec::new());
        }
        let mut arguments: Vec<OsString> = LOG.map(OsString::from).into();
        arguments.push(format!("--skip={skip}").into());
        arguments.push(format!("--max-count={count}").into());
        if let Some(file) = file {
            arguments.extend(["--follow", "--name-status", "--"].map(OsString::from));
            arguments.push(file.into());
        }
        let output = self.locally(&arguments, "")?;
        read(&output).ok_or(Denied::Unreadable)
    }
}

fn read(output: &[u8]) -> Option<Vec<HistoryEntry>> {
    let mut fields = output.split(|byte| *byte == 0).peekable();
    let mut entries = Vec::new();
    while let Some(id) = fields.next().filter(|id| !id.is_empty()) {
        let mut text = || Some(String::from_utf8_lossy(fields.next()?).into_owned());
        let (parents, author, written) = (text()?, text()?, text()?);
        let (names, subject) = (text()?, text()?);
        let words = |text: &str, between: &str| -> Vec<String> {
            let words = text.split(between).filter(|word| !word.is_empty());
            words.map(str::to_owned).collect()
        };
        // The file's own line starts with a line break; a merge has none.
        let status = fields.next_if(|field| field.starts_with(b"\n"));
        let path = match status {
            None => None,
            Some([_, b'R' | b'C', ..]) => {
                fields.next()?;
                Some(fields.next()?)
            }
            Some(_) => Some(fields.next()?),
        };
        entries.push(HistoryEntry {
            id: String::from_utf8_lossy(id).into_owned(),
            parents: words(&parents, " "),
            author,
            written: written.parse().ok()?,
            names: words(&names, ", "),
            subject,
            path: path.map(|path| PathBuf::from(OsStr::from_bytes(path))),
        });
    }
    Some(entries)
}
