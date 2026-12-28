// SPDX-License-Identifier: MIT

//! Folders inside projects that a build or an install makes again, such as
//! `node_modules` and `target`. A name alone proves nothing: a file beside the
//! folder must show which tool made it, and Git must track nothing inside.

use std::{
    collections::HashSet,
    ffi::{OsStr, OsString},
    fs,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use super::{Budget, CheckedRoot, children};
use crate::services::git;

/// Projects sit near the top of a home folder; deeper ones are left out.
const MAX_DEPTH: usize = 10;

/// One way to recognise a rebuildable folder.
struct Rule {
    folder: &'static str,
    /// One of these files must sit beside the folder. `*.py` stands for any such file.
    beside: &'static [&'static str],
    /// One of these must be inside, when the name alone could be a person's own folder.
    inside: &'static [&'static str],
    /// People also keep hand-made files under this name, so Git must ignore the folder.
    ignored_by_git: bool,
}

const NODE_LOCKS: &[&str] = &[
    "package-lock.json",
    "npm-shrinkwrap.json",
    "yarn.lock",
    "pnpm-lock.yaml",
    "bun.lock",
    "bun.lockb",
];
const NODE_RECORDS: &[&str] = &[
    ".package-lock.json",
    ".yarn-integrity",
    ".yarn-state.yml",
    ".modules.yaml",
];
const PYTHON_PROJECT: &[&str] = &[
    "pyproject.toml",
    "requirements.txt",
    "setup.py",
    "setup.cfg",
    "Pipfile",
    "uv.lock",
];
const GRADLE_PROJECT: &[&str] = &[
    "build.gradle",
    "build.gradle.kts",
    "settings.gradle",
    "settings.gradle.kts",
];
const PACKAGED_PROJECT: &[&str] = &["package.json", "pyproject.toml", "setup.py"];

const RULES: &[Rule] = &[
    // An installed app can ship `package.json` with `node_modules`, so the package
    // manager's own record is needed too.
    Rule {
        folder: "node_modules",
        beside: NODE_LOCKS,
        inside: &[],
        ignored_by_git: false,
    },
    Rule {
        folder: "node_modules",
        beside: &["package.json"],
        inside: NODE_RECORDS,
        ignored_by_git: false,
    },
    Rule {
        folder: "target",
        beside: &["Cargo.toml"],
        inside: &["CACHEDIR.TAG", ".rustc_info.json"],
        ignored_by_git: false,
    },
    Rule {
        folder: "target",
        beside: &["pom.xml"],
        inside: &["classes", "maven-status", "maven-archiver"],
        ignored_by_git: false,
    },
    Rule {
        folder: ".venv",
        beside: PYTHON_PROJECT,
        inside: &["pyvenv.cfg"],
        ignored_by_git: false,
    },
    Rule {
        folder: "venv",
        beside: PYTHON_PROJECT,
        inside: &["pyvenv.cfg"],
        ignored_by_git: false,
    },
    Rule {
        folder: "__pycache__",
        beside: &["*.py"],
        inside: &[],
        ignored_by_git: false,
    },
    Rule {
        folder: ".gradle",
        beside: GRADLE_PROJECT,
        inside: &[],
        ignored_by_git: false,
    },
    Rule {
        folder: ".next",
        beside: &["package.json"],
        inside: &["BUILD_ID", "build-manifest.json", "cache"],
        ignored_by_git: false,
    },
    Rule {
        folder: "build",
        beside: GRADLE_PROJECT,
        inside: &["classes", "intermediates", "libs", "outputs", "tmp"],
        ignored_by_git: false,
    },
    Rule {
        folder: "build",
        beside: &["CMakeLists.txt"],
        inside: &["CMakeCache.txt"],
        ignored_by_git: false,
    },
    Rule {
        folder: "build",
        beside: PACKAGED_PROJECT,
        inside: &[],
        ignored_by_git: true,
    },
    Rule {
        folder: "dist",
        beside: PACKAGED_PROJECT,
        inside: &[],
        ignored_by_git: true,
    },
];

/// Holds other people's packages or nothing worth finding, proven or not.
const NEVER_ENTERED: &[&str] = &["node_modules", "__pycache__", "venv"];

pub(super) struct Found {
    pub(super) path: PathBuf,
    /// The folder with the file that proves what `path` is.
    pub(super) project: PathBuf,
    pub(super) metadata: fs::Metadata,
}

/// Finds rebuildable folders below `home` without entering links, other drives,
/// hidden folders or anything in `skip`. `None` when cancelled.
pub(super) fn find(
    home: &CheckedRoot,
    skip: &HashSet<PathBuf>,
    budget: &mut Budget,
    cancel: &AtomicBool,
) -> Option<Vec<Found>> {
    let owner = fs::symlink_metadata(&home.path).ok().map(|it| it.uid());
    let mut found = Vec::new();
    let mut pending = vec![(home.path.clone(), 0)];
    while let Some((folder, depth)) = pending.pop() {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        let listing = Listing::read(&folder, home.dev);
        for (path, metadata) in listing.folders {
            if !budget.spend() {
                return Some(found);
            }
            if Some(metadata.uid()) != owner || skip.contains(&path) {
                continue;
            }
            let name = path.file_name().unwrap_or_default();
            if proof(name, &path, &listing.files).is_some() {
                found.push(Found {
                    project: folder.clone(),
                    path,
                    metadata,
                });
            } else if depth < MAX_DEPTH && is_entered(name, depth) {
                pending.push((path, depth + 1));
            }
        }
    }
    Some(found)
}

/// Whether `folder` is still what [`find`] took it for and Git has nothing in it.
pub(super) fn is_rebuildable(folder: &Path, cancel: &AtomicBool) -> bool {
    let (Some(parent), Some(name)) = (folder.parent(), folder.file_name()) else {
        return false;
    };
    proof(name, folder, &files_in(parent))
        .is_some_and(|proof| git_allows(parent, folder, proof == Proof::IfIgnored, cancel))
}

/// Whether a tool made `folder`, by its name and the files beside it alone.
pub(super) fn is_certain(folder: &Path) -> bool {
    let (Some(parent), Some(name)) = (folder.parent(), folder.file_name()) else {
        return false;
    };
    proof(name, folder, &files_in(parent)) == Some(Proof::Certain)
}

fn files_in(folder: &Path) -> HashSet<OsString> {
    fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|entry| entry.file_name())
        .collect()
}

fn git_allows(parent: &Path, folder: &Path, must_be_ignored: bool, cancel: &AtomicBool) -> bool {
    let Some(top) = git::repository_of(parent) else {
        return !must_be_ignored;
    };
    // No answer from Git counts as tracked.
    git::folder_state(&top, folder, cancel)
        .is_some_and(|state| !state.tracked && (state.ignored || !must_be_ignored))
}

struct Listing {
    folders: Vec<(PathBuf, fs::Metadata)>,
    files: HashSet<OsString>,
}

impl Listing {
    fn read(folder: &Path, dev: u64) -> Self {
        let mut listing = Self {
            folders: Vec::new(),
            files: HashSet::new(),
        };
        for (path, metadata) in children(folder, dev) {
            if metadata.is_dir() {
                listing.folders.push((path, metadata));
            } else if metadata.is_file()
                && let Some(name) = path.file_name()
            {
                listing.files.insert(name.to_owned());
            }
        }
        listing
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Proof {
    Certain,
    /// Only a folder Git ignores may be offered.
    IfIgnored,
}

fn proof(name: &OsStr, folder: &Path, beside: &HashSet<OsString>) -> Option<Proof> {
    let proven = |rule: &&Rule| {
        name == rule.folder
            && rule.beside.iter().any(|marker| holds(beside, marker))
            && (rule.inside.is_empty()
                || rule
                    .inside
                    .iter()
                    .any(|item| folder.join(item).symlink_metadata().is_ok()))
    };
    let mut matching = RULES.iter().filter(proven).peekable();
    matching.peek()?;
    Some(if matching.any(|rule| !rule.ignored_by_git) {
        Proof::Certain
    } else {
        Proof::IfIgnored
    })
}

fn holds(files: &HashSet<OsString>, marker: &str) -> bool {
    match marker.strip_prefix('*') {
        Some(ending) => files
            .iter()
            .any(|file| file.as_bytes().ends_with(ending.as_bytes())),
        None => files.contains(OsStr::new(marker)),
    }
}

/// Hidden folders hold installed software, and `~/snap` the data of apps.
fn is_entered(name: &OsStr, depth: usize) -> bool {
    !name.as_bytes().starts_with(b".")
        && !NEVER_ENTERED.iter().any(|never| name == *never)
        && (depth > 0 || name != "snap")
}

#[cfg(test)]
mod tests;
