// SPDX-License-Identifier: MIT

//! Lists, switches, makes, renames and deletes branches.

use super::{Changer, Denied, Failure, Tracking};

const FIELDS: &str = "--format=%(refname)%00%(objectname)%00%(symref)%00%(upstream)%00\
    %(upstream:track,nobracket)%00%(HEAD)%00%(committerdate:unix)%00%(contents:subject)";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Branch {
    /// Without `refs/heads/` or `refs/remotes/`.
    pub name: String,
    /// The newest commit.
    pub id: String,
    /// Known from a server rather than on this computer.
    pub remote: bool,
    pub current: bool,
    pub upstream: Option<Upstreamed>,
    /// Seconds since 1970.
    pub changed: i64,
    pub subject: String,
}

/// The server's branch that a branch follows.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Upstreamed {
    pub name: String,
    /// `None` when the server has deleted it.
    pub tracking: Option<Tracking>,
}

impl Changer {
    pub fn branches(&self) -> Result<Vec<Branch>, Denied> {
        let list = ["for-each-ref", FIELDS, "refs/heads", "refs/remotes"];
        let output = self.locally(&list, "")?;
        let text = String::from_utf8_lossy(&output);
        Ok(text.lines().filter_map(read_branch).collect())
    }

    /// Git refuses when it would overwrite changes that are not committed.
    pub fn switch(&self, name: &str) -> Result<(), Denied> {
        self.keeping_files(&["switch", "--quiet", "--no-guess", name])
    }

    /// Starts a branch here that follows `name`, such as `origin/topic`, and switches
    /// to it.
    pub fn follow(&self, name: &str) -> Result<(), Denied> {
        self.keeping_files(&["switch", "--quiet", "--track", name])
    }

    /// Makes a branch here and switches to it. Unfinished work comes along.
    pub fn create_branch(&self, name: &str) -> Result<(), Denied> {
        self.refuse_name(name)?;
        self.locally(&["switch", "--quiet", "--no-track", "--create", name], "")?;
        Ok(())
    }

    pub fn rename_branch(&self, name: &str, new: &str) -> Result<(), Denied> {
        self.refuse_name(new)?;
        self.locally(&["branch", "--move", name, new], "")?;
        Ok(())
    }

    /// How many commits nothing else holds, neither another branch nor a server.
    pub fn commits_only_on(&self, name: &str) -> Result<usize, Denied> {
        let branch = format!("refs/heads/{name}");
        // The pattern belongs to `--branches`, which leaves out `refs/heads/`.
        let except = format!("--exclude={name}");
        let count = self.locally(
            &[
                "rev-list",
                "--count",
                &branch,
                "--not",
                &except,
                "--branches",
                "--remotes",
                "--tags",
            ],
            "",
        )?;
        let count = String::from_utf8_lossy(&count);
        count.trim().parse().map_err(|_| Denied::Unreadable)
    }

    /// `id` is the commit the user saw; [`Self::bring_back`] takes it to undo this.
    pub fn delete_branch(&self, name: &str, id: &str) -> Result<(), Denied> {
        let branch = format!("refs/heads/{name}");
        let now = self.locally(&["rev-parse", "--verify", "--quiet", &branch], "")?;
        if String::from_utf8_lossy(&now).trim() != id {
            return Err(Denied::Moved);
        }
        self.locally(&["branch", "--quiet", "-D", name], "")?;
        Ok(())
    }

    pub fn bring_back(&self, name: &str, id: &str) -> Result<(), Denied> {
        self.locally(&["branch", "--no-track", name, id], "")?;
        Ok(())
    }

    pub(super) fn refuse_name(&self, name: &str) -> Result<(), Denied> {
        // Git reads these as options or as other names for a commit.
        if name.starts_with('-') || ["@", "HEAD"].contains(&name) {
            return Err(Denied::BadName);
        }
        let branch = format!("refs/heads/{name}");
        match self.locally(&["check-ref-format", &branch], "") {
            Ok(_) => Ok(()),
            Err(Failure::Refused(_)) => Err(Denied::BadName),
            Err(failure) => Err(failure.into()),
        }
    }
}

fn read_branch(line: &str) -> Option<Branch> {
    let fields: Vec<&str> = line.splitn(8, '\0').collect();
    let [full, id, symbolic, upstream, track, head, changed, subject] = fields[..] else {
        return None;
    };
    // `origin/HEAD` only points to another branch.
    if !symbolic.is_empty() {
        return None;
    }
    let (remote, name) = short(full)?;
    let upstream = short(upstream).map(|(_, name)| Upstreamed {
        name: name.to_owned(),
        tracking: (track != "gone").then(|| read_tracking(track)),
    });
    Some(Branch {
        name: name.to_owned(),
        id: id.to_owned(),
        remote,
        current: head == "*",
        upstream,
        changed: changed.parse().unwrap_or_default(),
        subject: subject.to_owned(),
    })
}

fn short(full: &str) -> Option<(bool, &str)> {
    let local = full.strip_prefix("refs/heads/").map(|name| (false, name));
    local.or_else(|| Some((true, full.strip_prefix("refs/remotes/")?)))
}

/// Reads `ahead 1, behind 2`, where either part can be missing.
fn read_tracking(track: &str) -> Tracking {
    let count = |word: &str| {
        let mut parts = track.split(", ");
        parts
            .find_map(|part| part.strip_prefix(word)?.trim().parse().ok())
            .unwrap_or_default()
    };
    Tracking {
        ahead: count("ahead"),
        behind: count("behind"),
    }
}
