// SPDX-License-Identifier: MIT

//! The history of a file from its menu, which the Git page of its project shows.

use std::{
    cell::RefCell,
    path::PathBuf,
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

struct Wanted {
    project: String,
    file: PathBuf,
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
    let wanted = Wanted {
        project: project.id,
        file,
        since: Instant::now(),
    };
    WANTED.replace(Some(wanted));
    Some(page)
}

pub(super) fn take_for(project: &str) -> Option<PathBuf> {
    WANTED.with_borrow_mut(|wanted| {
        let is_meant = wanted
            .as_ref()
            .is_some_and(|wanted| wanted.project == project);
        let wanted = is_meant.then(|| wanted.take()).flatten()?;
        (wanted.since.elapsed() < WANTED_FOR).then_some(wanted.file)
    })
}
