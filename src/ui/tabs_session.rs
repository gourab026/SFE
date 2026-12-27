// SPDX-License-Identifier: MIT

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::{
    model::Location,
    storage::writer::{self, Policy},
};

const SESSION_VERSION: u32 = 1;
const SESSION_FILE_NAME: &str = "tabs.toml";
pub(crate) const MAX_RESTORED_TABS: usize = 32;
const KIND_PATH: &str = "path";
const KIND_URI: &str = "uri";

const RESTORABLE_URI_SCHEMES: [&str; 13] = [
    "smb", "sftp", "ftp", "ftps", "dav", "davs", "trash", "network", "recent", "tags", "overview",
    "project", "projects",
];

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
struct StoredTab {
    #[serde(default)]
    kind: String,
    #[serde(default)]
    value: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
struct StoredSession {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    active: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    split: Option<SessionSplit>,
    #[serde(default)]
    tabs: Vec<StoredTab>,
}

/// The tabs split view shows, by their position in the session.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub(crate) struct SessionSplit {
    pub start: usize,
    pub end: usize,
    #[serde(default)]
    pub stacked: bool,
    /// The lower two of four panes. Versions without them show the upper two.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub below: Option<[usize; 2]>,
    /// Moved dividers in thousandths of the area: the first, then the one between
    /// the columns of four panes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dividers: Option<[u16; 2]>,
}

impl SessionSplit {
    /// Follows the panes to their new positions. An upper pane that was left out ends
    /// the split; a lower one leaves the upper two.
    fn remap(self, positions: &[Option<usize>]) -> Option<Self> {
        let position = |saved: usize| positions.get(saved).copied().flatten();
        let (start, end) = (position(self.start)?, position(self.end)?);
        let below = self
            .below
            .and_then(|[left, right]| Some([position(left)?, position(right)?]))
            .filter(|[left, right]| {
                left != right
                    && [left, right]
                        .iter()
                        .all(|pane| ![start, end].contains(pane))
            });
        let dividers = self
            .dividers
            .filter(|_| below.is_some() == self.below.is_some());
        (start != end).then_some(Self {
            start,
            end,
            stacked: self.stacked,
            below,
            dividers,
        })
    }
}

#[derive(Debug)]
pub(crate) struct RestoredSession {
    pub tabs: Vec<Location>,
    pub active: usize,
    pub split: Option<SessionSplit>,
}

pub(crate) fn session_path() -> PathBuf {
    crate::storage::config_directory().join(SESSION_FILE_NAME)
}

pub(crate) fn save(tabs: &[Location], active: usize, split: Option<SessionSplit>) {
    match session_contents(tabs, active, split) {
        Ok(contents) => drop(writer::save(
            session_path(),
            Some(contents.into_bytes()),
            Policy::State,
            Some("unable to save open tabs"),
        )),
        Err(error) => tracing::warn!(%error, "unable to save open tabs"),
    }
}

pub(crate) fn remove() {
    drop(writer::save(
        session_path(),
        None,
        Policy::State,
        Some("unable to clear saved tabs"),
    ));
}

pub(crate) fn load_restorable() -> Option<RestoredSession> {
    load_from(&session_path())
}

pub(crate) fn session_contents(
    tabs: &[Location],
    active: usize,
    split: Option<SessionSplit>,
) -> io::Result<String> {
    let mut stored = Vec::new();
    let mut positions = Vec::with_capacity(tabs.len());
    let mut stored_active = 0;
    for (index, location) in tabs.iter().enumerate() {
        let entry = if let Some(path) = location.native_path() {
            path.to_str()
                .filter(|_| path.is_absolute())
                .map(|value| StoredTab::from(KIND_PATH, value))
        } else {
            location
                .uri_value()
                .and_then(|value| restorable_uri(value).map(|_| StoredTab::from(KIND_URI, value)))
        };
        positions.push(entry.is_some().then_some(stored.len()));
        if let Some(entry) = entry {
            if index <= active {
                stored_active = stored.len();
            }
            stored.push(entry);
        }
    }
    let session = StoredSession {
        version: SESSION_VERSION,
        active: stored_active,
        split: split.and_then(|split| split.remap(&positions)),
        tabs: stored,
    };
    toml::to_string(&session).map_err(io::Error::other)
}

pub(crate) fn load_from(path: &Path) -> Option<RestoredSession> {
    parse(&fs::read_to_string(path).ok()?)
}

/// The saved `contents` with every tab at or under `old` moved to `new`.
pub(crate) fn relocate(contents: &str, old: &Location, new: &Location) -> Option<String> {
    let session = parse(contents)?;
    let tabs: Vec<_> = session
        .tabs
        .into_iter()
        .map(|tab| tab.rebase(old, new).unwrap_or(tab))
        .collect();
    session_contents(&tabs, session.active, session.split).ok()
}

pub(crate) fn parse(contents: &str) -> Option<RestoredSession> {
    let stored: StoredSession = toml::from_str(contents).ok()?;
    if stored.version != SESSION_VERSION {
        return None;
    }
    let mut tabs = Vec::new();
    let mut positions = Vec::with_capacity(stored.tabs.len());
    let mut active = 0;
    for (index, tab) in stored.tabs.iter().enumerate() {
        let location = (tabs.len() < MAX_RESTORED_TABS)
            .then(|| restorable_location(&tab.kind, &tab.value))
            .flatten();
        positions.push(location.is_some().then_some(tabs.len()));
        if let Some(location) = location {
            if index <= stored.active {
                active = tabs.len();
            }
            tabs.push(location);
        }
    }
    if tabs.is_empty() {
        return None;
    }
    let split = stored.split.and_then(|split| split.remap(&positions));
    Some(RestoredSession {
        active,
        tabs,
        split,
    })
}

impl StoredTab {
    fn from(kind: &str, value: &str) -> Self {
        Self {
            kind: kind.to_owned(),
            value: value.to_owned(),
        }
    }
}

fn restorable_location(kind: &str, value: &str) -> Option<Location> {
    match kind {
        KIND_PATH => {
            let path = PathBuf::from(value);
            path.is_absolute().then(|| Location::local(path))
        }
        KIND_URI => restorable_uri(value),
        _ => None,
    }
}

fn restorable_uri(value: &str) -> Option<Location> {
    let uri = gio::glib::Uri::parse(
        value,
        gio::glib::UriFlags::HAS_PASSWORD | gio::glib::UriFlags::HAS_AUTH_PARAMS,
    )
    .ok()?;
    let scheme = uri.scheme().to_ascii_lowercase();
    if !RESTORABLE_URI_SCHEMES.contains(&scheme.as_str())
        || crate::model::uri_contains_credentials(&uri)
    {
        return None;
    }
    match scheme.as_str() {
        "trash" if value != "trash:///" => return None,
        "recent" if value != "recent:///" => return None,
        "projects" if value != crate::model::PROJECTS_URI => return None,
        "overview" if value != crate::model::OVERVIEW_URI => {
            return Location::uri(value)
                .scan_page()
                .map(|_| Location::overview());
        }
        "tags" => {
            return Location::uri(value)
                .tag_view_id()
                .and_then(Location::tag_view);
        }
        "project" => {
            return Location::uri(value)
                .project_shown()
                .and_then(Location::project);
        }
        _ => {}
    }
    Some(Location::uri(value))
}

#[cfg(test)]
mod tests;
