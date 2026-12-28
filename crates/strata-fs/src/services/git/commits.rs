// SPDX-License-Identifier: MIT

//! Changes or takes back the newest commit, as long as no server has it.

use super::{Changer, Denied};

impl Changer {
    /// Adds what is ticked to the newest commit and gives it `message`.
    pub fn amend(&self, message: &str, seen: &str) -> Result<Option<String>, Denied> {
        self.refuse_sent(seen)?;
        let amend = ["commit", "--quiet", "--amend", "--allow-empty", "--file=-"];
        self.locally(&amend, message)?;
        self.head()
    }

    /// Takes back the newest commit and returns its message. Its changes stay, ticked.
    pub fn undo_commit(&self, seen: &str) -> Result<String, Denied> {
        self.refuse_sent(seen)?;
        let message = ["log", "-1", "--no-show-signature", "--format=%B", seen];
        let message = self.locally(&message, "")?;
        let commit = self.locally(&["cat-file", "commit", seen], "")?;
        if let Some(parent) = first_parent(&commit) {
            self.locally(&["update-ref", "-m", "undo", "HEAD", &parent, seen], "")?;
        } else {
            // Taken from `HEAD` itself, the repository would no longer be one.
            let branch = self.branch()?.ok_or(Denied::NoBranch)?;
            self.locally(&["update-ref", "-d", &branch, seen], "")?;
        }
        Ok(String::from_utf8_lossy(&message).trim_end().to_owned())
    }

    fn refuse_sent(&self, seen: &str) -> Result<(), Denied> {
        self.refuse_moved(seen)?;
        self.refuse_unfinished()?;
        let contains = format!("--contains={seen}");
        let holders = ["for-each-ref", "--count=1", &contains, "refs/remotes"];
        if self.locally(&holders, "")?.is_empty() {
            Ok(())
        } else {
            Err(Denied::Sent)
        }
    }
}

/// Read from the commit itself: in a shallow clone Git hides a parent it lacks.
fn first_parent(commit: &[u8]) -> Option<String> {
    let commit = String::from_utf8_lossy(commit);
    let mut header = commit.lines().take_while(|line| !line.is_empty());
    header.find_map(|line| Some(line.strip_prefix("parent ")?.to_owned()))
}
