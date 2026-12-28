// SPDX-License-Identifier: MIT

//! What the Git page of a project shows first when something elsewhere opens it.

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use super::{at, find, look_up};
use crate::{
    model::{FileEntry, Location},
    services::git,
    ui::preferences::PreferenceManager,
};

/// A page that takes longer to find its repositories does not jump to a file anymore.
const WANTED_FOR: Duration = Duration::from_secs(10);

pub(super) enum Target {
    /// The history of this file.
    History(PathBuf),
    /// The changes in this repository.
    Changes(PathBuf),
}

struct Wanted {
    project: String,
    target: Target,
    since: Instant,
}

thread_local! {
    static WANTED: RefCell<Option<Wanted>> = const { RefCell::new(None) };
}

/// Whether the Git page of a project can show the history of this file.
pub(crate) fn is_offered(entry: &FileEntry) -> bool {
    if entry.is_directory() || !PreferenceManager::shared().git_in_projects() {
        return false;
    }
    let project = at(&entry.location).and_then(|id| find(&id));
    let (Some(project), Some(file)) = (project, entry.location.native_path()) else {
        return false;
    };
    // Network folders are left out, as a slow server would hold up the menu.
    let roots = look_up::roots(&project).local;
    if !roots.iter().any(|root| file.starts_with(root)) {
        return false;
    }
    let top = git::repository_of(file);
    top.is_some() && roots.iter().any(|root| git::repository_of(root) == top)
}

/// Remembers the file for the page, and returns where that page is.
pub(crate) fn ask_for(entry: &FileEntry) -> Option<Location> {
    let file = entry.location.native_path()?.to_owned();
    let project = find(&at(&entry.location)?)?;
    let page = project.location()?;
    want(project.id, Target::History(file));
    Some(page)
}

/// Remembers the repository for the page, and returns where that page is.
pub(super) fn ask_for_changes(project: &str, top: &Path) -> Option<Location> {
    let page = Location::project(project)?;
    want(project.to_owned(), Target::Changes(top.to_owned()));
    Some(page)
}

fn want(project: String, target: Target) {
    let wanted = Wanted {
        project,
        target,
        since: Instant::now(),
    };
    WANTED.replace(Some(wanted));
}

pub(super) fn take_for(project: &str) -> Option<Target> {
    WANTED.with_borrow_mut(|wanted| {
        let is_meant = wanted
            .as_ref()
            .is_some_and(|wanted| wanted.project == project);
        let wanted = is_meant.then(|| wanted.take()).flatten()?;
        (wanted.since.elapsed() < WANTED_FOR).then_some(wanted.target)
    })
}
