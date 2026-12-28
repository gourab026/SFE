// SPDX-License-Identifier: MIT

//! Fetches from, pulls from and pushes to a server. Nothing is ever forced.

use std::{path::PathBuf, sync::atomic::AtomicBool};

use super::{Changer, Denied, Failure, Progress, Refusal, Unfinished};

const FIELDS: &str = "--format=%(upstream)%00%(upstream:remotename)%00%(push:remotename)";

/// How a run that contacts a server is watched and stopped.
#[derive(Clone, Copy)]
pub struct Online<'a> {
    pub cancel: &'a AtomicBool,
    pub progress: &'a dyn Fn(Progress),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Pulled {
    /// The server had nothing new.
    Nothing,
    Commits(usize),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Merged {
    Complete,
    Conflicts,
}

/// Why a server did not do what was asked.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Trouble {
    Offline,
    SignIn,
    /// ssh does not know this server yet, or its key has changed.
    UnknownServer,
    NoSuchRepository,
    /// Neither `https` nor `ssh`.
    Address,
    /// The server's own words, such as those of a protected branch.
    Refused(String),
}

/// Which servers the checked out branch belongs to.
#[derive(Debug, Default)]
struct Route {
    /// In full, such as `refs/remotes/origin/main`.
    upstream: Option<String>,
    from: Option<String>,
    to: Option<String>,
}

impl Changer {
    /// Gets what is new on the server. No file and no branch of the user changes.
    pub fn fetch(&self, online: Online<'_>) -> Result<(), Denied> {
        let remote = self.choose(self.route()?.from, None)?;
        self.fetch_from(&remote, online)
    }

    /// Fetches and moves the branch forward. `seen` is the newest commit the user saw.
    pub fn pull(&self, seen: &str, online: Online<'_>) -> Result<Pulled, Denied> {
        self.refuse_moved(seen)?;
        self.refuse_unfinished()?;
        let route = self.route()?;
        let upstream = route.upstream.ok_or(Denied::NoUpstream)?;
        // A branch can also follow another one on this computer.
        if let Some(remote) = route.from {
            self.fetch_from(&remote, online)?;
        }
        self.refuse_moved(seen)?;
        match self.apart(&upstream)? {
            (_, 0) => Ok(Pulled::Nothing),
            (0, behind) => {
                self.keeping_files(&["merge", "--ff-only", "--quiet", &upstream])?;
                Ok(Pulled::Commits(behind))
            }
            (_, behind) => Err(Denied::BothChanged(behind)),
        }
    }

    /// Merges what the last fetch brought.
    pub fn merge_upstream(&self, seen: &str) -> Result<Merged, Denied> {
        self.refuse_moved(seen)?;
        self.refuse_unfinished()?;
        let upstream = self.upstream()?;
        let branch = self.branch()?.ok_or(Denied::NoBranch)?;
        let message = format!("Merge {} into {}", short(&upstream), short(&branch));
        let merge = ["merge", "--quiet", "--ff", "-m", &message, &upstream];
        match self.keeping_files(&merge) {
            Ok(()) => Ok(Merged::Complete),
            Err(_) if self.unfinished()? == Some(Unfinished::Merge) => Ok(Merged::Conflicts),
            Err(denied) => Err(denied),
        }
    }

    /// Pushes the checked out branch under its own name. `remote` is needed only after
    /// [`Denied::WhichRemote`].
    pub fn push(&self, seen: &str, remote: Option<&str>, online: Online<'_>) -> Result<(), Denied> {
        self.refuse_moved(seen)?;
        let branch = self.branch()?.ok_or(Denied::NoBranch)?;
        let route = self.route()?;
        let remote = self.choose(route.to, remote)?;
        let refspec = format!("{branch}:{branch}");
        let mut push = vec![
            "push",
            "--porcelain",
            "--progress",
            "--no-follow-tags",
            "--recurse-submodules=no",
        ];
        if route.upstream.is_none() {
            push.push("--set-upstream");
        }
        push.extend(["--", &remote, &refspec]);
        self.remotely(&push, online).map_err(refused_push)?;
        Ok(())
    }

    /// Runs a command that writes files and names those Git would have to overwrite.
    pub(super) fn keeping_files(&self, arguments: &[&str]) -> Result<(), Denied> {
        match self.locally(arguments, "") {
            Ok(_) => Ok(()),
            Err(Failure::Refused(refusal)) => Err(in_the_way(refusal)),
            Err(failure) => Err(failure.into()),
        }
    }

    /// The server's branch as the last fetch left it, in full.
    pub(super) fn upstream(&self) -> Result<String, Denied> {
        self.route()?.upstream.ok_or(Denied::NoUpstream)
    }

    fn fetch_from(&self, remote: &str, online: Online<'_>) -> Result<(), Denied> {
        let fetch = [
            "fetch",
            "--progress",
            "--prune",
            "--no-recurse-submodules",
            "--",
            remote,
        ];
        self.remotely(&fetch, online).map_err(from_server)?;
        Ok(())
    }

    /// How many commits only this branch and only `upstream` have.
    fn apart(&self, upstream: &str) -> Result<(usize, usize), Denied> {
        let range = format!("HEAD...{upstream}");
        let count = ["rev-list", "--left-right", "--count", &range, "--"];
        let output = match self.locally(&count, "") {
            Ok(output) => output,
            // The server has deleted the branch.
            Err(Failure::Refused(_)) => return Err(Denied::NoUpstream),
            Err(failure) => return Err(failure.into()),
        };
        let output = String::from_utf8_lossy(&output);
        let mut counts = output.split_whitespace().map(str::parse);
        match (counts.next(), counts.next()) {
            (Some(Ok(mine)), Some(Ok(theirs))) => Ok((mine, theirs)),
            _ => Err(Denied::Unreadable),
        }
    }

    fn route(&self) -> Result<Route, Denied> {
        let Some(branch) = self.branch()? else {
            return Ok(Route::default());
        };
        let output = self.locally(&["for-each-ref", FIELDS, &branch], "")?;
        let output = String::from_utf8_lossy(&output);
        let mut fields = output.trim_end().split('\0').map(|field| {
            // `.` stands for this repository.
            (!field.is_empty() && field != ".").then(|| field.to_owned())
        });
        let mut next = || fields.next().flatten();
        Ok(Route {
            upstream: next(),
            from: next(),
            to: next(),
        })
    }

    fn choose(&self, set: Option<String>, wanted: Option<&str>) -> Result<String, Denied> {
        if let Some(remote) = set {
            return Ok(remote);
        }
        let mut remotes = self.remotes()?;
        let usual = wanted.unwrap_or("origin");
        if remotes.iter().any(|remote| remote == usual) {
            return Ok(usual.to_owned());
        }
        match remotes.len() {
            0 => Err(Denied::NoRemote),
            1 if wanted.is_none() => Ok(remotes.remove(0)),
            _ => Err(Denied::WhichRemote(remotes)),
        }
    }
}

fn short(full: &str) -> &str {
    let local = full.strip_prefix("refs/heads/");
    local
        .or_else(|| full.strip_prefix("refs/remotes/"))
        .unwrap_or(full)
}

fn in_the_way(refusal: Refusal) -> Denied {
    if !refusal.message.contains("would be overwritten by") {
        return Denied::Failed(Failure::Refused(refusal));
    }
    let files = refusal.message.lines();
    let files = files.filter_map(|line| line.strip_prefix('\t'));
    Denied::WouldOverwrite(files.map(PathBuf::from).collect())
}

fn refused_push(failure: Failure) -> Denied {
    let Failure::Refused(refusal) = failure else {
        return failure.into();
    };
    let output = String::from_utf8_lossy(&refusal.output).into_owned();
    // `!`, the branches, and the reason, separated by tabs.
    let reason = output
        .lines()
        .find_map(|line| line.strip_prefix("!\t")?.split('\t').nth(1));
    match reason {
        Some(reason) if reason.starts_with("[rejected]") => Denied::ServerAhead,
        Some(reason) => Denied::Server(Trouble::Refused(server_words(&refusal.message, reason))),
        None => from_server(Failure::Refused(refusal)),
    }
}

fn server_words(message: &str, reason: &str) -> String {
    let words: Vec<&str> = message
        .lines()
        .filter_map(|line| line.strip_prefix("remote:"))
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    if words.is_empty() {
        reason.to_owned()
    } else {
        words.join("\n")
    }
}

pub(super) fn from_server(failure: Failure) -> Denied {
    let trouble = match &failure {
        Failure::Refused(refusal) => trouble(&refusal.message),
        _ => None,
    };
    trouble.map_or_else(|| Denied::Failed(failure), Denied::Server)
}

/// Git has no codes for these, only its English sentences.
fn trouble(message: &str) -> Option<Trouble> {
    let signs: [(Trouble, &[&str]); 5] = [
        (
            Trouble::Address,
            &["' not allowed", "Unable to find remote helper"],
        ),
        (
            Trouble::UnknownServer,
            &[
                "Host key verification failed",
                "SSL certificate problem",
                "server certificate verification failed",
            ],
        ),
        (
            Trouble::SignIn,
            &[
                "Authentication failed",
                "could not read Username",
                "could not read Password",
                "Permission denied",
                "Permission to ",
                "The requested URL returned error: 401",
                "The requested URL returned error: 403",
            ],
        ),
        (
            Trouble::Offline,
            &[
                "Could not resolve",
                "Couldn't connect",
                "Failed to connect",
                "Connection refused",
                "Connection reset",
                "Connection timed out",
                "Network is unreachable",
                "No route to host",
                "Operation too slow",
                "Operation timed out",
                "Temporary failure in name resolution",
            ],
        ),
        (
            Trouble::NoSuchRepository,
            &[
                "Repository not found",
                "does not appear to be a git repository",
                "' not found",
                "does not exist",
            ],
        ),
    ];
    let found = signs
        .into_iter()
        .find(|(_, words)| words.iter().any(|words| message.contains(words)));
    found.map(|(trouble, _)| trouble)
}
