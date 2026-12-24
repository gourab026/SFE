// SPDX-License-Identifier: MIT

//! Sidebar sections the user made. The folders stay ordinary bookmarks shared
//! with other apps; a section only says which of them it lists.

use serde::{Deserialize, Serialize};

use super::PreferenceManager;

#[cfg(test)]
mod tests;

/// Long enough for any heading that fits the sidebar.
pub(in crate::ui) const NAME_LIMIT: usize = 60;

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub(in crate::ui) struct OwnSection {
    pub(in crate::ui) id: u32,
    pub(in crate::ui) name: String,
    pub(in crate::ui) collapsed: bool,
    /// URIs of the pinned folders it lists. A URI without a pin is ignored.
    pub(in crate::ui) folders: Vec<String>,
}

/// The user's sections in sidebar order.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(transparent)]
pub(in crate::ui) struct OwnSections(pub(in crate::ui) Vec<OwnSection>);

/// A heading on one line, or `None` when nothing is left of it.
pub(in crate::ui) fn section_name(typed: &str) -> Option<String> {
    let name: String = typed
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(NAME_LIMIT)
        .collect();
    (!name.is_empty()).then_some(name)
}

impl OwnSections {
    pub(in crate::ui) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(in crate::ui) fn position(&self, id: u32) -> Option<usize> {
        self.0.iter().position(|section| section.id == id)
    }

    pub(in crate::ui) fn get(&self, id: u32) -> Option<&OwnSection> {
        self.0.iter().find(|section| section.id == id)
    }

    /// The section listing `folder`, or `None` when it shows under Pinned.
    pub(in crate::ui) fn section_of(&self, folder: &str) -> Option<u32> {
        self.0
            .iter()
            .find(|section| section.folders.iter().any(|listed| listed == folder))
            .map(|section| section.id)
    }

    /// Adds a section after the others and returns its id.
    pub(in crate::ui) fn add(&mut self, name: String) -> u32 {
        let id = self
            .0
            .iter()
            .map(|section| section.id)
            .max()
            .map_or(1, |highest| highest.wrapping_add(1).max(1));
        self.0.push(OwnSection {
            id,
            name,
            ..OwnSection::default()
        });
        id
    }

    pub(in crate::ui) fn rename(&mut self, id: u32, name: String) -> bool {
        match self.0.iter_mut().find(|section| section.id == id) {
            Some(section) if section.name != name => {
                section.name = name;
                true
            }
            _ => false,
        }
    }

    /// Its folders stay pinned, and show under Pinned from now on.
    pub(in crate::ui) fn remove(&mut self, id: u32) -> bool {
        let before = self.0.len();
        self.0.retain(|section| section.id != id);
        self.0.len() != before
    }

    /// Moves a section to `boundary`, counted between the sections as they are
    /// shown: 0 is before the first one.
    pub(in crate::ui) fn move_to(&mut self, id: u32, boundary: usize) -> bool {
        let Some(from) = self.position(id) else {
            return false;
        };
        if boundary > self.0.len() || boundary == from || boundary == from + 1 {
            return false;
        }
        let section = self.0.remove(from);
        self.0
            .insert(boundary - usize::from(boundary > from), section);
        true
    }

    pub(in crate::ui) fn move_by_one(&mut self, id: u32, down: bool) -> bool {
        match self.position(id) {
            Some(index) if down => self.move_to(id, index + 2),
            Some(index) if index > 0 => self.move_to(id, index - 1),
            _ => false,
        }
    }

    /// Lists `folders` under `section`, or under Pinned, and nowhere else.
    pub(in crate::ui) fn file_under(&mut self, section: Option<u32>, folders: &[String]) -> bool {
        let before = self.clone();
        for own in &mut self.0 {
            if section != Some(own.id) {
                own.folders.retain(|listed| !folders.contains(listed));
                continue;
            }
            for folder in folders {
                if !own.folders.contains(folder) {
                    own.folders.push(folder.clone());
                }
            }
        }
        *self != before
    }
}

impl PreferenceManager {
    pub(in crate::ui) fn sidebar_sections(&self) -> OwnSections {
        self.preferences.borrow().sidebar_sections.clone()
    }

    /// Applies `edit` and saves only when it changed something.
    pub(in crate::ui) fn edit_sidebar_sections<T>(
        &self,
        edit: impl FnOnce(&mut OwnSections) -> T,
    ) -> T {
        let mut sections = self.sidebar_sections();
        let result = edit(&mut sections);
        if sections != self.preferences.borrow().sidebar_sections {
            self.preferences.borrow_mut().sidebar_sections = sections;
            self.save_preferences();
        }
        result
    }

    pub(in crate::ui) fn sidebar_section_collapsed(&self, id: u32) -> bool {
        self.preferences
            .borrow()
            .sidebar_sections
            .get(id)
            .is_some_and(|section| section.collapsed)
    }

    pub(in crate::ui) fn set_sidebar_section_collapsed(&self, id: u32, collapsed: bool) {
        self.edit_sidebar_sections(|sections| {
            if let Some(section) = sections.0.iter_mut().find(|section| section.id == id) {
                section.collapsed = collapsed;
            }
        });
    }
}
