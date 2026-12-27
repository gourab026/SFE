// SPDX-License-Identifier: MIT

//! What a repository has on GitHub, as of its last fetch or push.
//!
//! A remote's address can hold an access token, and `branch.<name>.remote` may be an
//! address instead of a name. Neither leaves this module: callers get a
//! [`GitHubRepository`], which has no room for one.

use std::{fmt, path::Path, sync::atomic::AtomicBool};

use serde::{Deserialize, Serialize};

use super::{Git, program};

/// Longer subjects are cut: a hostile repository can make one of any length.
const MAX_SUBJECT: usize = 200;

/// A repository on github.com, named the way the scan service accepts.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct GitHubRepository {
    owner: String,
    name: String,
}

/// GitHub ignores the case of names, and a remote may spell them either way.
impl PartialEq for GitHubRepository {
    fn eq(&self, other: &Self) -> bool {
        self.owner.eq_ignore_ascii_case(&other.owner) && self.name.eq_ignore_ascii_case(&other.name)
    }
}

impl Eq for GitHubRepository {}

impl From<GitHubRepository> for String {
    fn from(repository: GitHubRepository) -> Self {
        repository.address()
    }
}

impl TryFrom<String> for GitHubRepository {
    type Error = &'static str;

    fn try_from(address: String) -> Result<Self, Self::Error> {
        Self::from_remote(&address).ok_or("not a repository on GitHub")
    }
}

impl GitHubRepository {
    pub fn address(&self) -> String {
        format!("https://github.com/{self}")
    }

    /// Reads a remote's address, and drops what does not name the repository.
    pub fn from_remote(address: &str) -> Option<Self> {
        let (host, path) = host_and_path(address.trim())?;
        let on_github = ["github.com", "www.github.com", "ssh.github.com"]
            .iter()
            .any(|known| host.eq_ignore_ascii_case(known));
        let (owner, name) = path.trim_matches('/').split_once('/')?;
        let name = name.strip_suffix(".git").unwrap_or(name);
        (on_github && is_plain(owner, "-") && is_plain(name, "-_.")).then(|| Self {
            owner: owner.to_owned(),
            name: name.to_owned(),
        })
    }
}

/// `owner/name`.
impl fmt::Display for GitHubRepository {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.owner, self.name)
    }
}

/// Splits a web or SSH address, or SSH's short form `user@host:path`.
fn host_and_path(address: &str) -> Option<(&str, &str)> {
    let (authority, path) = match address.split_once("://") {
        Some((scheme, rest)) => {
            let known = ["https", "http", "ssh"]
                .iter()
                .any(|known| scheme.eq_ignore_ascii_case(known));
            rest.split_once('/').filter(|_| known)?
        }
        None => address.split_once(':')?,
    };
    let host = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    let host = host.split_once(':').map_or(host, |(host, _port)| host);
    Some((host, path))
}

fn is_plain(name: &str, punctuation: &str) -> bool {
    name.starts_with(|first: char| first.is_ascii_alphanumeric())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || punctuation.contains(c))
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Published {
    /// `None` when the remote is not a repository on GitHub, or there is none.
    pub repository: Option<GitHubRepository>,
    /// `None` when the checked out branch follows no remote branch.
    pub upstream: Option<Upstream>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Upstream {
    pub remote: String,
    /// The branch's name on the remote, which can differ from the local one.
    pub branch: String,
    /// The newest commit of the checked out branch that its upstream has too. `None`
    /// when they share none, or the upstream is gone.
    pub pushed: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Commit {
    pub id: String,
    /// In seconds since 1970.
    pub time: i64,
    pub subject: String,
}

/// Where the repository at `top` is published. `None` as for [`super::status`].
pub fn published(top: &Path, cancel: &AtomicBool) -> Option<Published> {
    Git::new(program()?, top, cancel).published()
}

/// The branches known to be on `remote`, the most recently changed first.
pub fn remote_branches(
    top: &Path,
    remote: &str,
    limit: usize,
    cancel: &AtomicBool,
) -> Option<Vec<String>> {
    Git::new(program()?, top, cancel).remote_branches(remote, limit)
}

/// The commits known to be on `branch` of `remote`, the newest first.
pub fn remote_commits(
    top: &Path,
    (remote, branch): (&str, &str),
    limit: usize,
    cancel: &AtomicBool,
) -> Option<Vec<Commit>> {
    Git::new(program()?, top, cancel).remote_commits(remote, branch, limit)
}

struct Followed {
    remote: String,
    branch: String,
    tracking: String,
}

impl Git<'_> {
    fn published(&mut self) -> Option<Published> {
        self.disarm()?;
        let followed = self.followed()?;
        let remote = match &followed {
            Some(followed) => Some(followed.remote.clone()),
            None => self.main_remote()?,
        };
        let repository = match remote {
            Some(remote) => self.on_github(&remote)?,
            None => None,
        };
        let upstream = match followed {
            Some(followed) => Some(Upstream {
                pushed: self.shared_commit(&followed.tracking)?,
                remote: followed.remote,
                branch: followed.branch,
            }),
            None => None,
        };
        Some(Published {
            repository,
            upstream,
        })
    }

    /// The remote branch the checked out branch follows, if any.
    fn followed(&self) -> Option<Option<Followed>> {
        // Exits with 1 when a commit is checked out rather than a branch.
        let head = self.text(&["symbolic-ref", "--quiet", "HEAD"], &[0, 1])?;
        if head.is_empty() {
            return Some(None);
        }
        let format = "--format=%(upstream)%00%(upstream:remotename)%00%(upstream:remoteref)";
        let line = self.text(&["for-each-ref", "--count=1", format, &head], &[0])?;
        Some(parse_followed(&line))
    }

    /// `origin`, or the only remote there is.
    fn main_remote(&self) -> Option<Option<String>> {
        let listing = self.text(&["remote"], &[0])?;
        let mut names = listing.lines().filter(|name| is_remote_name(name));
        let first = names.next();
        let main = if first == Some("origin") || names.any(|name| name == "origin") {
            Some("origin")
        } else {
            first.filter(|_| listing.lines().count() == 1)
        };
        Some(main.map(str::to_owned))
    }

    fn on_github(&self, remote: &str) -> Option<Option<GitHubRepository>> {
        // Exits with 2 when there is no such remote.
        let address = self.text(&["remote", "get-url", "--", remote], &[0, 2])?;
        Some(GitHubRepository::from_remote(&address))
    }

    fn shared_commit(&self, tracking: &str) -> Option<Option<String>> {
        // Exits with 1 without a shared commit, with 128 when either side is missing.
        let commit = self.text(&["merge-base", "HEAD", tracking], &[0, 1, 128])?;
        Some((!commit.is_empty()).then_some(commit))
    }

    fn remote_branches(&mut self, remote: &str, limit: usize) -> Option<Vec<String>> {
        self.disarm()?;
        let below = format!("refs/remotes/{remote}/");
        // One more, because the remote's HEAD is listed too and names another branch.
        let count = format!("--count={}", limit.saturating_add(1));
        let format = "--format=%(refname) %(symref)";
        let sort = "--sort=-committerdate";
        let listing = self.text(&["for-each-ref", sort, &count, format, &below], &[0])?;
        let branches = listing
            .lines()
            .filter_map(|line| line.strip_prefix(&below)?.strip_suffix(' '))
            .take(limit);
        Some(branches.map(str::to_owned).collect())
    }

    fn remote_commits(&mut self, remote: &str, branch: &str, limit: usize) -> Option<Vec<Commit>> {
        self.commits(&format!("refs/remotes/{remote}/{branch}"), limit, &[0])
    }

    pub(super) fn commits(
        &mut self,
        revision: &str,
        limit: usize,
        accepted: &[i32],
    ) -> Option<Vec<Commit>> {
        self.disarm()?;
        let count = format!("--max-count={limit}");
        // Unlike `log`, `rev-list` never runs the signature checker the settings name.
        let listing = self.run(
            &[
                "rev-list",
                &count,
                "--encoding=UTF-8",
                "--format=%ct %s",
                revision,
                "--",
            ],
            accepted,
        )?;
        Some(parse_commits(&String::from_utf8_lossy(&listing)))
    }

    fn text(&self, arguments: &[&str], accepted: &[i32]) -> Option<String> {
        let output = String::from_utf8(self.run(arguments, accepted)?).ok()?;
        Some(output.trim_end_matches('\n').to_owned())
    }
}

/// `branch.<name>.remote` can also be `.` for this repository, or an address.
fn is_remote_name(name: &str) -> bool {
    !name.is_empty() && name != "." && !name.contains(':')
}

fn parse_followed(line: &str) -> Option<Followed> {
    let mut fields = line.split('\0');
    let (tracking, remote, branch) = (fields.next()?, fields.next()?, fields.next()?);
    let branch = branch.strip_prefix("refs/heads/")?;
    (tracking.starts_with("refs/remotes/") && is_remote_name(remote)).then(|| Followed {
        remote: remote.to_owned(),
        branch: branch.to_owned(),
        tracking: tracking.to_owned(),
    })
}

/// Each commit is a line `commit <id>` and a line with its time and subject.
fn parse_commits(listing: &str) -> Vec<Commit> {
    let mut lines = listing.split('\n');
    let mut commits = Vec::new();
    while let (Some(id), Some(details)) = (lines.next(), lines.next()) {
        let id = id.strip_prefix("commit ");
        if let (Some(id), Some((time, subject))) = (id, details.split_once(' ')) {
            commits.push(Commit {
                id: id.to_owned(),
                time: time.parse().unwrap_or_default(),
                subject: subject.chars().take(MAX_SUBJECT).collect(),
            });
        }
    }
    commits
}
