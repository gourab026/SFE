// SPDX-License-Identifier: MIT

//! Projects: named sets of folders, files, apps and links with their notes,
//! tabs and automations. Everything is kept by reference; nothing is moved.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::model::Location;

mod recent;
mod rules;
mod store;
mod summary;

pub(super) use recent::GENERATED;
pub use recent::{RecentFile, recent_files};
pub use rules::{Rule, WaitingFile, parse_extensions};
pub use store::{Snapshot, change, load};
pub use summary::{Summary, TypeUse, summarize};

pub const MAX_NAME_CHARS: usize = 64;

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ItemKind {
    #[default]
    Folder,
    File,
    App,
    Link,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct Item {
    pub kind: ItemKind,
    /// A URI for folders, files and links; a desktop file id for apps.
    pub target: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Opened together with the project.
    pub open: bool,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct Snippet {
    pub title: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct Task {
    pub text: String,
    pub done: bool,
}

/// A custom action that belongs to the project.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct ActionLink {
    pub id: String,
    /// Run when the project opens.
    pub on_open: bool,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub colour: String,
    pub icon: String,
    pub items: Vec<Item>,
    /// The saved tabs and split view, in the format of the window session file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tabs: Option<String>,
    /// Open a terminal in the first folder together with the project.
    pub terminal: bool,
    pub notes: String,
    pub snippets: Vec<Snippet>,
    pub tasks: Vec<Task>,
    pub actions: Vec<ActionLink>,
    pub rules: Vec<Rule>,
    /// Fields a newer version wrote, kept so saving here does not drop them.
    #[serde(flatten)]
    pub other: BTreeMap<String, serde_json::Value>,
}

impl Project {
    pub fn new(name: String, colour: String, icon: String) -> Self {
        Self {
            id: glib::uuid_string_random().replace('-', ""),
            name,
            colour,
            icon,
            ..Self::default()
        }
    }

    pub fn location(&self) -> Option<Location> {
        Location::project(&self.id)
    }

    /// Adds `item` unless the project already has it.
    pub fn add(&mut self, item: Item) -> bool {
        let known = self
            .items
            .iter()
            .any(|known| known.target == item.target && known.kind == item.kind);
        if !known {
            self.items.push(item);
        }
        !known
    }

    /// The project's folders on this computer, in the order shown.
    pub fn folders(&self) -> Vec<PathBuf> {
        self.items
            .iter()
            .filter(|item| item.kind == ItemKind::Folder)
            .filter_map(Item::path)
            .collect()
    }

    pub fn contains(&self, path: &Path) -> bool {
        self.folders().iter().any(|folder| path.starts_with(folder))
    }

    /// Points everything at or under `old` to the same place under `new`.
    pub fn relocate(&mut self, old: &Location, new: &Location) {
        let follow = |target: &mut String| {
            if let Some(moved) = location_from_target(target)
                .and_then(|location| location.rebase(old, new))
                .and_then(|location| target_for(&location))
            {
                *target = moved;
            }
        };
        for item in &mut self.items {
            if matches!(item.kind, ItemKind::Folder | ItemKind::File) {
                follow(&mut item.target);
            }
        }
        for rule in &mut self.rules {
            follow(&mut rule.from);
            follow(&mut rule.to);
        }
    }
}

impl Item {
    /// A folder or file, unless its address carries a user name or password.
    pub fn for_location(location: &Location, folder: bool) -> Option<Self> {
        Some(Self {
            kind: if folder {
                ItemKind::Folder
            } else {
                ItemKind::File
            },
            target: target_for(location)?,
            ..Self::default()
        })
    }

    pub fn app(id: String, name: String) -> Self {
        Self {
            kind: ItemKind::App,
            target: id,
            name: Some(name),
            open: true,
        }
    }

    pub fn link(address: String, name: Option<String>) -> Self {
        Self {
            kind: ItemKind::Link,
            target: address,
            name,
            open: true,
        }
    }

    pub fn location(&self) -> Option<Location> {
        matches!(self.kind, ItemKind::Folder | ItemKind::File)
            .then(|| location_from_target(&self.target))
            .flatten()
    }

    pub fn path(&self) -> Option<PathBuf> {
        self.location()?.native_path().map(Path::to_path_buf)
    }

    pub fn label(&self) -> String {
        if let Some(name) = self.name.as_ref().filter(|name| !name.trim().is_empty()) {
            return name.clone();
        }
        self.location()
            .map_or_else(|| self.target.clone(), |location| location.display_name())
    }
}

/// The saved form of a folder or file; `None` for one SFE must not keep.
pub fn target_for(location: &Location) -> Option<String> {
    if let Some(path) = location.native_path() {
        return glib::filename_to_uri(path, None).ok().map(Into::into);
    }
    let uri = location.uri_value()?;
    (!location.is_collection() && !has_credentials(uri)).then(|| uri.to_owned())
}

pub fn location_from_target(target: &str) -> Option<Location> {
    if let Ok((path, host)) = glib::filename_from_uri(target) {
        return host
            .is_none_or(|host| host == "localhost")
            .then(|| Location::local(path));
    }
    glib::Uri::is_valid(target, glib::UriFlags::NONE)
        .is_ok()
        .then(|| Location::uri(target))
}

fn has_credentials(uri: &str) -> bool {
    glib::Uri::parse(
        uri,
        glib::UriFlags::HAS_PASSWORD | glib::UriFlags::HAS_AUTH_PARAMS,
    )
    .is_ok_and(|uri| crate::model::uri_contains_credentials(&uri))
}

/// The address a typed link opens. A bare `example.com` becomes an https link.
pub fn parse_link(text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() || text.contains(char::is_whitespace) {
        return None;
    }
    let bare = !text.contains("://") && !text.starts_with("mailto:");
    if bare
        && !text
            .split('/')
            .next()
            .is_some_and(|host| host.contains('.'))
    {
        return None;
    }
    let address = if bare {
        format!("https://{text}")
    } else {
        text.to_owned()
    };
    let uri = glib::Uri::parse(
        &address,
        glib::UriFlags::HAS_PASSWORD | glib::UriFlags::HAS_AUTH_PARAMS,
    )
    .ok()?;
    let scheme = uri.scheme().to_ascii_lowercase();
    let runs_code = matches!(scheme.as_str(), "file" | "javascript" | "data");
    (!runs_code && !crate::model::uri_contains_credentials(&uri)).then_some(address)
}

/// A name fit to save: trimmed, on one line and not too long.
pub fn clean_name(name: &str) -> Option<String> {
    let name = name.trim();
    let fits = !name.is_empty()
        && name.chars().count() <= MAX_NAME_CHARS
        && !name.contains(char::is_control);
    fits.then(|| name.to_owned())
}

/// Whether an action belongs to projects that `folder` is not part of.
pub fn action_belongs_elsewhere(projects: &[Project], action: &str, folder: Option<&Path>) -> bool {
    let mut owners = projects
        .iter()
        .filter(|project| project.actions.iter().any(|link| link.id == action))
        .peekable();
    owners.peek().is_some()
        && !owners.any(|project| folder.is_some_and(|folder| project.contains(folder)))
}

#[cfg(test)]
mod tests;
