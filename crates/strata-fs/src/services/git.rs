// SPDX-License-Identifier: MIT

//! Reads the state of Git repositories by running the system's `git`.
//!
//! A repository can be hostile: an extracted archive brings its own `.git/config`,
//! which can name commands for `git status` to run. Every run therefore turns those
//! settings off and allows no transport.

use std::{
    ffi::{OsStr, OsString},
    io::Read,
    os::unix::{ffi::OsStrExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, ChildStdout, Command, Stdio},
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use rustix::process::{Pid, Signal, kill_process_group};

use strata_core::{storage, trusted_command};

mod action;
mod approvals;
mod branches;
mod change;
mod changes;
mod commits;
mod conflicts;
mod details;
mod discard;
mod graph;
mod history;
mod ignore;
mod look;
mod patch;
mod picks;
mod progress;
mod published;
mod risks;
mod run;
mod sync;
mod trust;

pub use action::{Action, Effect, Preview};
pub use approvals::Approvals;
pub use branches::{Branch, Upstreamed};
pub use change::{Changer, Denied};
pub use changes::{Change, ChangedFile, Side};
pub use conflicts::{Choice, ConflictFile, Conflicted, Merging, Piece, Unfinished, Version};
pub use details::CommittedFile;
pub use graph::{GraphRow, graph};
pub use history::HistoryEntry;
pub use look::Look;
pub use patch::{Diff, DiffLine, Hunk, LineKind};
pub use picks::{Count, Picks};
pub use progress::Progress;
pub use published::{
    Commit, GitHubRepository, Published, Upstream, published, remote_branches, remote_commits,
};
pub use risks::{Checks, Risk};
pub use run::{Failure, Reach, Refusal};
pub use sync::{Merged, Online, Pulled, Trouble};
pub use trust::{Brought, Programs, brought_programs};

const TIME_LIMIT: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(20);
const MAX_OUTPUT: u64 = 32 * 1024 * 1024;
/// `GIT_CONFIG_COUNT`, which carries the overrides safely, arrived in Git 2.31.
const MINIMUM_VERSION: (u32, u32) = (2, 31);
/// A pointer to Git's folder is one path.
const MAX_POINTER: u64 = 8 * 1024;
const COMMAND_SETTINGS: &str = r"^(filter\..*|core\.worktree)$";

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Status {
    /// `None` when a commit is checked out rather than a branch.
    pub branch: Option<String>,
    /// `None` when the branch follows no remote branch.
    pub tracking: Option<Tracking>,
    /// Changed, staged and untracked items, without the conflicts.
    pub changes: usize,
    pub conflicts: usize,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Tracking {
    pub ahead: usize,
    pub behind: usize,
}

/// What Git says about one folder of a repository.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct FolderState {
    /// Git tracks at least one file inside.
    pub tracked: bool,
    pub ignored: bool,
}

/// The repository `path` is in, by the nearest folder holding `.git`.
pub fn repository_of(path: &Path) -> Option<PathBuf> {
    path.ancestors()
        .find(|folder| folder.join(".git").symlink_metadata().is_ok())
        .map(Path::to_path_buf)
}

/// Where Git keeps what belongs to the checkout at `top`. A linked checkout names it
/// in a file.
pub fn git_folder(top: &Path) -> Option<PathBuf> {
    let place = top.join(".git");
    if place.is_dir() {
        return Some(place);
    }
    let text = storage::read_untrusted(&place, MAX_POINTER).ok()?;
    let folder = text.strip_prefix(b"gitdir: ")?.trim_ascii_end();
    Some(top.join(OsStr::from_bytes(folder)))
}

/// The state of the repository at `top`, or `None` when Git is missing or too old,
/// refuses the repository, takes too long, or `cancel` is set.
pub fn status(top: &Path, cancel: &AtomicBool) -> Option<Status> {
    Git::new(program()?, top, cancel).status()
}

/// The newest `limit` commits of the checked out branch, newest first. `None` for the
/// reasons [`status`] has none.
pub fn latest_commits(top: &Path, limit: usize, cancel: &AtomicBool) -> Option<Vec<Commit>> {
    // Exits with 128 before the first commit.
    Git::new(program()?, top, cancel).commits("HEAD", limit, &[0, 128])
}

/// How the repository at `top` treats `folder` inside it. `None` for the reasons
/// [`status`] has none, and when `folder` is outside `top`.
pub fn folder_state(top: &Path, folder: &Path, cancel: &AtomicBool) -> Option<FolderState> {
    let inside = folder
        .strip_prefix(top)
        .ok()
        .filter(|inside| !inside.as_os_str().is_empty())?;
    Git::new(program()?, top, cancel).folder_state(inside)
}

fn program() -> Option<&'static Path> {
    static PROGRAM: OnceLock<Option<PathBuf>> = OnceLock::new();
    PROGRAM
        .get_or_init(|| {
            let program = trusted_command::resolve("git").ok()?;
            let cancel = AtomicBool::new(false);
            let git = Git::new(&program, Path::new("/"), &cancel);
            let version = parse_version(&git.run(&["version"], &[0])?)?;
            (version >= MINIMUM_VERSION).then_some(program)
        })
        .as_deref()
}

/// Settings that win over every config file, the repository's own included.
struct Settings(Vec<(OsString, &'static str)>);

impl Settings {
    fn base() -> Self {
        Self(
            [
                ("core.fsmonitor", "false"),
                ("core.hooksPath", "/dev/null"),
                ("submodule.recurse", "false"),
            ]
            .map(|(key, value)| (key.into(), value))
            .into(),
        )
    }

    /// Turns off every listed filter command. `None` when the repository moves its
    /// work tree, so its paths would not be the ones shown.
    fn disarm(&mut self, listing: &[u8]) -> Option<()> {
        for key in listing.split(|byte| *byte == 0) {
            let lower = key.to_ascii_lowercase();
            if lower == b"core.worktree" {
                return None;
            }
            let value = match lower.rsplit(|byte| *byte == b'.').next() {
                Some(b"clean" | b"smudge" | b"process") => "",
                Some(b"required") => "false",
                _ => continue,
            };
            self.0.push((OsStr::from_bytes(key).to_owned(), value));
        }
        Some(())
    }
}

struct Git<'a> {
    program: &'a Path,
    top: &'a Path,
    settings: Settings,
    deadline: Instant,
    max_output: u64,
    cancel: &'a AtomicBool,
}

impl<'a> Git<'a> {
    fn new(program: &'a Path, top: &'a Path, cancel: &'a AtomicBool) -> Self {
        Self {
            program,
            top,
            settings: Settings::base(),
            deadline: Instant::now() + TIME_LIMIT,
            max_output: MAX_OUTPUT,
            cancel,
        }
    }

    /// Turns off the commands the repository names, before anything reads its files.
    fn disarm(&mut self) -> Option<()> {
        // Exits with 1 when nothing matches.
        let listing = self.run(
            &[
                "config",
                "--includes",
                "-z",
                "--name-only",
                "--get-regexp",
                COMMAND_SETTINGS,
            ],
            &[0, 1],
        )?;
        self.settings.disarm(&listing)
    }

    fn status(&mut self) -> Option<Status> {
        self.disarm()?;
        let output = self.run(
            &[
                "status",
                "--porcelain=v2",
                "-z",
                "--branch",
                "--no-renames",
                "--untracked-files=normal",
                "--ignore-submodules=all",
            ],
            &[0],
        )?;
        Some(parse_status(&output))
    }

    fn folder_state(&mut self, inside: &Path) -> Option<FolderState> {
        self.disarm()?;
        // `check-ignore` refuses literal pathspecs; `./` keeps a leading `:` a plain name.
        let folder = Path::new(".").join(inside);
        let query = |arguments: &[&str]| -> Vec<OsString> {
            let mut query: Vec<OsString> = arguments.iter().map(OsString::from).collect();
            query.push(folder.clone().into_os_string());
            query
        };
        let tracked = self.run(
            &query(&["--literal-pathspecs", "ls-files", "-z", "--cached", "--"]),
            &[0],
        )?;
        // Exits with 1 when the folder is not ignored.
        let ignored = self.run(&query(&["check-ignore", "--"]), &[0, 1])?;
        Some(FolderState {
            tracked: !tracked.is_empty(),
            ignored: !ignored.is_empty(),
        })
    }

    fn run(&self, arguments: &[impl AsRef<OsStr>], accepted: &[i32]) -> Option<Vec<u8>> {
        let mut child = self.command(arguments).spawn().ok()?;
        let output = child
            .stdout
            .take()
            .and_then(|stdout| self.read(stdout))
            .filter(|_| self.exits_with(&mut child, accepted));
        if output.is_none() {
            stop(&mut child);
        }
        output
    }

    fn command(&self, arguments: &[impl AsRef<OsStr>]) -> Command {
        let mut command = Command::new(self.program);
        crate::child_environment::restore_command(&mut command);
        for (name, _) in crate::host::variables() {
            if name.as_bytes().starts_with(b"GIT_") {
                command.env_remove(name);
            }
        }
        command
            .args(["--no-optional-locks", "-C"])
            .arg(self.top)
            .args(arguments)
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_ASKPASS", "/bin/false")
            // A partial clone fetches missing objects through commands its config names.
            .env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_ALLOW_PROTOCOL", "")
            .env("LC_ALL", "C")
            .env("GIT_CONFIG_COUNT", self.settings.0.len().to_string());
        for (index, (key, value)) in self.settings.0.iter().enumerate() {
            command
                .env(format!("GIT_CONFIG_KEY_{index}"), key)
                .env(format!("GIT_CONFIG_VALUE_{index}"), value);
        }
        command.current_dir("/");
        let mut command = crate::host::attached(command);
        command
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        command
    }

    fn read(&self, stdout: ChildStdout) -> Option<Vec<u8>> {
        let (sender, receiver) = mpsc::channel();
        let limit = self.max_output;
        std::thread::spawn(move || {
            let mut output = Vec::new();
            let read = stdout.take(limit + 1).read_to_end(&mut output);
            let _ = sender.send(read.is_ok().then_some(output));
        });
        while !self.is_over() {
            match receiver.recv_timeout(POLL) {
                Ok(output) => return output.filter(|output| output.len() as u64 <= limit),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return None,
            }
        }
        None
    }

    fn exits_with(&self, child: &mut Child, accepted: &[i32]) -> bool {
        while !self.is_over() {
            match child.try_wait() {
                Ok(Some(status)) => {
                    return status.code().is_some_and(|code| accepted.contains(&code));
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(1)),
                Err(_) => return false,
            }
        }
        false
    }

    fn is_over(&self) -> bool {
        self.cancel.load(Ordering::Relaxed) || Instant::now() >= self.deadline
    }
}

/// Ends a run that is still going, with everything it started.
fn stop(child: &mut Child) {
    if !matches!(child.try_wait(), Ok(None)) {
        return;
    }
    if let Some(group) = i32::try_from(child.id()).ok().and_then(Pid::from_raw) {
        let _ = kill_process_group(group, Signal::KILL);
    }
    let _ = child.wait();
}

fn parse_version(output: &[u8]) -> Option<(u32, u32)> {
    let text = std::str::from_utf8(output).ok()?;
    let mut numbers = text.split_whitespace().nth(2)?.split('.');
    Some((numbers.next()?.parse().ok()?, numbers.next()?.parse().ok()?))
}

fn parse_status(output: &[u8]) -> Status {
    let mut status = Status::default();
    for record in output.split(|byte| *byte == 0) {
        match record.first() {
            Some(b'#') => read_header(&mut status, &String::from_utf8_lossy(record)),
            Some(b'1' | b'2' | b'?') => status.changes += 1,
            Some(b'u') => status.conflicts += 1,
            _ => {}
        }
    }
    status
}

fn read_header(status: &mut Status, header: &str) {
    if let Some(branch) = header.strip_prefix("# branch.head ") {
        status.branch = (branch != "(detached)").then(|| branch.to_owned());
    } else if let Some(counts) = header.strip_prefix("# branch.ab ") {
        status.tracking = parse_tracking(counts);
    }
}

fn parse_tracking(counts: &str) -> Option<Tracking> {
    let (ahead, behind) = counts.split_once(' ')?;
    Some(Tracking {
        ahead: ahead.strip_prefix('+')?.parse().ok()?,
        behind: behind.strip_prefix('-')?.parse().ok()?,
    })
}

#[cfg(test)]
mod tests;
