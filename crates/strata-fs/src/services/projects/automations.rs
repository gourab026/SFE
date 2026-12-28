// SPDX-License-Identifier: MIT

//! What SFE watches for in the repositories of a project.

use serde::{Deserialize, Serialize};

const MEGABYTE: u64 = 1_000_000;

/// None of these changes anything by itself.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct GitAutomations {
    pub remind_uncommitted: bool,
    pub uncommitted_days: u16,
    pub remind_unpushed: bool,
    pub unpushed_days: u16,
    pub find_secrets: bool,
    pub find_large: bool,
    /// In megabytes.
    pub large: u16,
    pub suggest_ignoring: bool,
    pub suggest_deleting: bool,
    /// The only one that contacts a server.
    pub fetch: bool,
}

impl Default for GitAutomations {
    fn default() -> Self {
        Self {
            remind_uncommitted: true,
            uncommitted_days: 2,
            remind_unpushed: true,
            unpushed_days: 2,
            find_secrets: true,
            find_large: true,
            large: 50,
            suggest_ignoring: true,
            suggest_deleting: false,
            fetch: false,
        }
    }
}

impl GitAutomations {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// The most bytes a file may have before a commit asks about it.
    pub fn largest(&self) -> Option<u64> {
        self.find_large.then(|| u64::from(self.large) * MEGABYTE)
    }
}
