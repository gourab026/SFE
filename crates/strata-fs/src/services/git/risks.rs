// SPDX-License-Identifier: MIT

//! Looks through what the next commit takes for things people regret to publish.

use std::{
    ffi::OsStr,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

use super::{
    Change, Changer, Denied, Diff, LineKind,
    changes::{DIFF, change_of, path_of},
};

/// Paths in one command, so that its line does not get too long.
const AT_ONCE: usize = 200;
const PRIVATE_KEY: &str = "-----BEGIN [A-Z0-9 ]*PRIVATE KEY";

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Checks {
    pub secrets: bool,
    /// Files with more bytes than this are named.
    pub largest: Option<u64>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Risk {
    /// Files with this name usually hold passwords or keys.
    Name,
    PrivateKey,
    /// A key for an online service.
    Token,
    Large(u64),
}

/// How the keys of one service start, and how many more characters they have at least.
struct Token {
    start: &'static str,
    more: usize,
}

const TOKENS: [Token; 14] = [
    token("AKIA", 16),
    token("ghp_", 36),
    token("gho_", 36),
    token("ghs_", 36),
    token("github_pat_", 22),
    token("glpat-", 20),
    token("xoxb-", 10),
    token("xoxp-", 10),
    token("sk_live_", 20),
    token("rk_live_", 20),
    token("AIza", 35),
    token("sk-ant-", 20),
    token("sk-proj-", 20),
    token("npm_", 36),
];

const fn token(start: &'static str, more: usize) -> Token {
    Token { start, more }
}

/// A file as the next commit has it.
struct Taken {
    path: PathBuf,
    id: String,
    change: Change,
}

impl Changer {
    /// What `checks` finds in the files the next commit takes, each file named once.
    pub fn risks(&self, checks: Checks) -> Result<Vec<(PathBuf, Risk)>, Denied> {
        if checks == Checks::default() {
            return Ok(Vec::new());
        }
        let taken = self.taken()?;
        let mut risks = Vec::new();
        if checks.secrets {
            let is_named = |file: &&Taken| file.change == Change::New && is_private(&file.path);
            let named = taken.iter().filter(is_named);
            risks.extend(named.map(|file| (file.path.clone(), Risk::Name)));
            for files in taken.chunks(AT_ONCE) {
                risks.extend(self.secrets_in(files)?);
            }
        }
        if let Some(largest) = checks.largest {
            let sizes = self.sizes(&taken)?;
            let large = taken.iter().zip(sizes).filter(|(_, size)| *size > largest);
            risks.extend(large.map(|(file, size)| (file.path.clone(), Risk::Large(size))));
        }
        risks.sort_by(|(one, _), (other, _)| one.cmp(other));
        risks.dedup_by(|(one, _), (other, _)| one == other);
        Ok(risks)
    }

    fn taken(&self) -> Result<Vec<Taken>, Denied> {
        let raw = [
            "diff",
            "--cached",
            "--raw",
            "-z",
            "--no-ext-diff",
            "--no-renames",
            "--no-abbrev",
            "--ignore-submodules=none",
        ];
        let raw = self.locally(&raw, "")?;
        let mut fields = raw.split(|byte| *byte == 0);
        let mut taken = Vec::new();
        while let (Some(about), Some(path)) = (fields.next(), fields.next()) {
            taken.extend(read_taken(about, path));
        }
        Ok(taken)
    }

    fn sizes(&self, files: &[Taken]) -> Result<Vec<u64>, Denied> {
        if files.is_empty() {
            return Ok(Vec::new());
        }
        let ids: String = files.iter().map(|file| format!("{}\n", file.id)).collect();
        let sizes = self.locally(&["cat-file", "--batch-check=%(objectsize)"], ids)?;
        let sizes = String::from_utf8_lossy(&sizes);
        // A file that is not here, such as in a partial clone, has no size to read.
        let sizes = sizes.lines().map(|size| size.parse().unwrap_or_default());
        Ok(sizes.collect())
    }

    /// Git finds the few files that can have a key; only those are read here.
    fn secrets_in(&self, files: &[Taken]) -> Result<Vec<(PathBuf, Risk)>, Denied> {
        let mut pattern = PRIVATE_KEY.to_owned();
        for token in &TOKENS {
            pattern += &format!("|{}[A-Za-z0-9_-]{{{}}}", token.start, token.more);
        }
        let pattern = format!("-G{pattern}");
        let find = [
            "diff",
            "--cached",
            "--name-only",
            "-z",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
            &pattern,
            "--",
        ];
        let mut find = find.map(OsStr::new).to_vec();
        find.extend(files.iter().map(|file| file.path.as_os_str()));
        let found = self.locally(&find, "")?;
        let mut secrets = Vec::new();
        for path in found
            .split(|byte| *byte == 0)
            .filter(|path| !path.is_empty())
        {
            let path = path_of(path);
            if let Some(risk) = self.added_secret(&path)? {
                secrets.push((path, risk));
            }
        }
        Ok(secrets)
    }

    /// Lines that only go away, or stay, are not published by this commit.
    fn added_secret(&self, path: &Path) -> Result<Option<Risk>, Denied> {
        let mut arguments = DIFF.map(OsStr::new).to_vec();
        arguments.extend(["--cached", "--no-renames", "--"].map(OsStr::new));
        arguments.push(path.as_os_str());
        let diff = Diff::read(self.locally(&arguments, "")?);
        let mut lines = diff.hunks.iter().flat_map(|hunk| &hunk.lines);
        Ok(lines.find_map(|line| {
            let is_added = line.kind == LineKind::Added;
            is_added.then(|| secret_in(&line.text)).flatten()
        }))
    }
}

/// Reads `:<mode> <mode> <id> <id> <letter>` and the path after it.
fn read_taken(about: &[u8], path: &[u8]) -> Option<Taken> {
    let about = String::from_utf8_lossy(about);
    let parts: Vec<&str> = about.split(' ').collect();
    let [_, mode, _, id, letter] = parts[..] else {
        return None;
    };
    let change = change_of(*letter.as_bytes().first()?)?;
    // Neither a deleted file nor the link to another repository has content here.
    let has_content = change != Change::Deleted && mode != "160000";
    has_content.then(|| Taken {
        path: path_of(path),
        id: id.to_owned(),
        change,
    })
}

fn secret_in(line: &[u8]) -> Option<Risk> {
    let line = String::from_utf8_lossy(line);
    if line.contains("-----BEGIN ") && line.contains("PRIVATE KEY") {
        return Some(Risk::PrivateKey);
    }
    let is_part = |letter: &char| letter.is_ascii_alphanumeric() || "_-".contains(*letter);
    let has = |token: &Token| {
        line.match_indices(token.start).any(|(at, start)| {
            // Such as `task-ant-…`, which only looks like one.
            let is_start = !line[..at].ends_with(|letter: char| is_part(&letter));
            let rest = line[at + start.len()..].chars();
            is_start && rest.take_while(is_part).count() >= token.more
        })
    };
    TOKENS.iter().any(has).then_some(Risk::Token)
}

/// Whether files with this name usually hold passwords or keys.
fn is_private(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().as_bytes();
    let name = String::from_utf8_lossy(name).to_lowercase();
    let is_example = ["example", "sample", "template", "dist"]
        .iter()
        .any(|ending| name.ends_with(ending));
    let is_settings = name == ".env" || name.starts_with(".env.");
    let is_known = [
        ".git-credentials",
        ".netrc",
        ".pgpass",
        "id_dsa",
        "id_ecdsa",
        "id_ed25519",
        "id_rsa",
    ]
    .contains(&name.as_str());
    let is_store = [".jks", ".kdbx", ".keystore", ".p12", ".pfx", ".ppk"]
        .iter()
        .any(|ending| name.ends_with(ending));
    (is_settings && !is_example) || is_known || is_store
}
