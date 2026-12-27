// SPDX-License-Identifier: MIT

//! The order of the sidebar's sections, which all sit below the standard places.

use super::{PreferenceManager, own_sections::OwnSections};

#[cfg(test)]
mod tests;

const OWN_PREFIX: &str = "own:";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::ui) enum SidebarSection {
    Pinned,
    Devices,
    Projects,
    Tags,
    /// One the user made, by its id.
    Own(u32),
}

/// In their first order. The user's own sections start out above them.
const BUILT_IN: [SidebarSection; 4] = [
    SidebarSection::Pinned,
    SidebarSection::Devices,
    SidebarSection::Projects,
    SidebarSection::Tags,
];

impl SidebarSection {
    pub(in crate::ui) fn key(self) -> String {
        match self {
            Self::Pinned => "pinned".to_owned(),
            Self::Devices => "devices".to_owned(),
            Self::Projects => "projects".to_owned(),
            Self::Tags => "tags".to_owned(),
            Self::Own(id) => format!("{OWN_PREFIX}{id}"),
        }
    }

    pub(in crate::ui) fn from_key(key: &str) -> Option<Self> {
        if let Some(id) = key.strip_prefix(OWN_PREFIX) {
            return id.parse().ok().map(Self::Own);
        }
        BUILT_IN.into_iter().find(|section| section.key() == key)
    }
}

/// Where a new section goes: below the user's other ones, else above Pinned.
pub(in crate::ui) fn new_section_index(order: &[SidebarSection]) -> usize {
    let is_own = |section: &SidebarSection| matches!(section, SidebarSection::Own(_));
    let after_own = order.iter().rposition(is_own).map(|index| index + 1);
    let above_pinned = || {
        order
            .iter()
            .position(|section| *section == SidebarSection::Pinned)
    };
    after_own.or_else(above_pinned).unwrap_or(0)
}

/// Every section once, in the saved order as far as it goes.
fn resolve(saved: &[String], own: &OwnSections) -> Vec<SidebarSection> {
    let mut order: Vec<SidebarSection> = Vec::new();
    let is_there = |section: &SidebarSection| match section {
        SidebarSection::Own(id) => own.get(*id).is_some(),
        _ => true,
    };
    for section in saved.iter().filter_map(|key| SidebarSection::from_key(key)) {
        if is_there(&section) && !order.contains(&section) {
            order.push(section);
        }
    }
    for (index, section) in BUILT_IN.into_iter().enumerate() {
        if !order.contains(&section) {
            let above = BUILT_IN[..index]
                .iter()
                .rev()
                .find_map(|earlier| order.iter().position(|listed| listed == earlier));
            order.insert(above.map_or(0, |above| above + 1), section);
        }
    }
    for section in own.0.iter().map(|own| SidebarSection::Own(own.id)) {
        if !order.contains(&section) {
            order.insert(new_section_index(&order), section);
        }
    }
    order
}

/// Moves `section` directly before `next`, or to the end.
fn place_before(
    order: &mut Vec<SidebarSection>,
    section: SidebarSection,
    next: Option<SidebarSection>,
) {
    if next == Some(section) {
        return;
    }
    order.retain(|listed| *listed != section);
    let index = order.iter().position(|listed| Some(*listed) == next);
    order.insert(index.unwrap_or(order.len()), section);
}

impl PreferenceManager {
    pub(in crate::ui) fn sidebar_section_order(&self) -> Vec<SidebarSection> {
        let preferences = self.preferences.borrow();
        resolve(
            &preferences.sidebar_section_order,
            &preferences.sidebar_sections,
        )
    }

    /// Moves `section` directly before `next`, or below all others. Says whether that
    /// changed anything.
    pub(in crate::ui) fn move_sidebar_section(
        &self,
        section: SidebarSection,
        next: Option<SidebarSection>,
    ) -> bool {
        let before = self.sidebar_section_order();
        let mut order = before.clone();
        place_before(&mut order, section, next);
        if order == before {
            return false;
        }
        {
            let mut preferences = self.preferences.borrow_mut();
            // Menus list the user's sections in the order the sidebar has them.
            preferences.sidebar_sections.0.sort_by_key(|own| {
                order
                    .iter()
                    .position(|section| *section == SidebarSection::Own(own.id))
            });
            let is_first_order = order == resolve(&[], &preferences.sidebar_sections);
            preferences.sidebar_section_order = if is_first_order {
                Vec::new()
            } else {
                order.iter().map(|section| section.key()).collect()
            };
        }
        self.save_preferences();
        true
    }
}
