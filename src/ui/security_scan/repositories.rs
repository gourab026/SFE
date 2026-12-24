// SPDX-License-Identifier: MIT

//! The repositories on GitHub that a project's folders belong to.

use std::{
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};

use crate::{
    adapters::mount_watch,
    services::{
        git::{self, GitHubRepository, Upstream},
        projects::Project,
    },
    ui::disk_space::is_network_mount,
};

/// Used while the checked out branch follows none.
const USUAL_REMOTE: &str = "origin";

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Repository {
    pub(super) top: PathBuf,
    pub(super) on_github: GitHubRepository,
    pub(super) upstream: Option<Upstream>,
}

impl Repository {
    pub(super) fn remote(&self) -> &str {
        self.upstream
            .as_ref()
            .map_or(USUAL_REMOTE, |upstream| &upstream.remote)
    }

    /// The branch to scan, if anything of the checked out one is on GitHub.
    pub(super) fn pushed_branch(&self) -> Option<&str> {
        let upstream = self.upstream.as_ref()?;
        upstream.pushed.as_ref()?;
        Some(&upstream.branch)
    }

    pub(super) fn name(&self) -> String {
        self.top.file_name().map_or_else(
            || self.on_github.to_string(),
            |name| name.to_string_lossy().into(),
        )
    }
}

/// The folders to look in. A network folder can keep Git waiting for minutes.
pub(super) fn local_folders(project: &Project) -> Vec<PathBuf> {
    let mounts = mount_watch::latest();
    let mut folders = project.folders();
    folders.retain(|path| !is_network_mount(path) && !mounts.is_remote_share(path));
    folders
}

/// Blocks. `None` when cancelled.
pub(super) fn find(folders: &[PathBuf], cancel: &AtomicBool) -> Option<Vec<Repository>> {
    let mut tops: Vec<PathBuf> = Vec::new();
    for top in folders
        .iter()
        .filter_map(|folder| git::repository_of(folder))
    {
        if !tops.contains(&top) {
            tops.push(top);
        }
    }
    let found = tops
        .into_iter()
        .filter_map(|top| {
            let published = git::published(&top, cancel)?;
            Some(Repository {
                on_github: published.repository?,
                upstream: published.upstream,
                top,
            })
        })
        .collect();
    (!cancel.load(Ordering::Relaxed)).then_some(found)
}
