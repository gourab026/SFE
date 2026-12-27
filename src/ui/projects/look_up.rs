// SPDX-License-Identifier: MIT

//! What a project's folders can tell, read off the interface thread.

use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::atomic::AtomicBool,
    time::{SystemTime, UNIX_EPOCH},
};

use gtk::gio;

use crate::{
    adapters::{
        mount_watch,
        probes::{self, Presence},
    },
    services::{
        git,
        projects::{Item, ItemKind, Project, Repository},
    },
    ui::disk_space::is_network_mount,
};

/// Enough for a month of steady work.
const COMMITS_READ: usize = 1000;

pub(super) struct Roots {
    pub(super) local: Vec<PathBuf>,
    /// Some of the project is on the network, and is not looked into.
    pub(super) skipped_network: bool,
}

pub(super) fn roots(project: &Project) -> Roots {
    let mounts = mount_watch::latest();
    let (remote, local): (Vec<_>, Vec<_>) = project
        .items
        .iter()
        .filter_map(Item::path)
        .partition(|path| is_network_mount(path) || mounts.is_remote_share(path));
    Roots {
        local,
        skipped_network: !remote.is_empty(),
    }
}

/// The targets of items that are not where they were.
pub(super) async fn missing(project: &Project) -> BTreeSet<String> {
    let apps = project
        .items
        .iter()
        .filter(|item| item.kind == ItemKind::App)
        .filter(|item| gio_unix::DesktopAppInfo::new(&item.target).is_none())
        .map(|item| item.target.clone());
    let mut missing: BTreeSet<_> = apps.collect();
    let (targets, locations): (Vec<_>, Vec<_>) = project
        .items
        .iter()
        .filter_map(|item| Some((item.target.clone(), item.location()?)))
        .unzip();
    let found = probes::presence(&locations, &gio::Cancellable::new()).await;
    let absent = targets
        .into_iter()
        .zip(found)
        .filter(|(_, presence)| matches!(presence, Presence::Absent))
        .map(|(target, _)| target);
    missing.extend(absent);
    missing
}

/// Every repository the project reaches into, once.
pub(super) fn repositories(roots: &[PathBuf], cancel: &AtomicBool) -> Vec<Repository> {
    let mut tops: Vec<PathBuf> = Vec::new();
    for top in roots.iter().filter_map(|root| git::repository_of(root)) {
        if !tops.contains(&top) {
            tops.push(top);
        }
    }
    tops.into_iter()
        .filter_map(|top| {
            Some(Repository {
                status: git::status(&top, cancel)?,
                commits: git::latest_commits(&top, COMMITS_READ, cancel).unwrap_or_default(),
                top,
            })
        })
        .collect()
}

pub(super) fn unix_seconds(at: SystemTime) -> Option<i64> {
    let since = at.duration_since(UNIX_EPOCH).ok()?;
    i64::try_from(since.as_secs()).ok()
}
