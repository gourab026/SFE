// SPDX-License-Identifier: MIT

//! The user's own sidebar sections: listing pinned folders under them, naming
//! them in place, and moving folders between them.

use std::rc::Rc;

use gtk::prelude::*;

use crate::{
    model::Location,
    ui::{
        collection_edit::kept_focus_in_inactive_window,
        preferences::own_sections::{NAME_LIMIT, OwnSection, OwnSections, section_name},
    },
};

use super::{
    SidebarState,
    pinned_drop::{self, FolderDragCache, PinPlace},
    places::is_standard_place_location,
    sidebar_places::ListedPin,
    sidebar_sections::SidebarSection,
};

mod menus;
#[cfg(test)]
mod tests;

pub(super) use menus::install;

/// A section whose name is being typed. A new one is stored only once named.
#[derive(Default)]
pub(super) struct SectionDraft {
    section: Option<u32>,
    /// The folder that moves into a new section.
    folder: Option<Location>,
    text: String,
    /// Kept when a rebuild replaces the field; a fresh field selects its text.
    cursor: Option<i32>,
    field: Option<gtk::Entry>,
}

/// How a section names `location`, whichever way its path was spelled.
fn folder_uri(location: &Location) -> String {
    crate::adapters::gio_file_for_location(location)
        .uri()
        .to_string()
}

/// Folding a section needs no rebuild, so it is left out of the comparison.
fn listed_alike(left: &OwnSections, right: &OwnSections) -> bool {
    left.0.len() == right.0.len()
        && left.0.iter().zip(&right.0).all(|(left, right)| {
            (left.id, &left.name, &left.folders) == (right.id, &right.name, &right.folders)
        })
}

impl SidebarState {
    pub(super) fn follow_sections(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.preference_manager.bind_preference(
            &self.widget,
            |manager| (manager.sidebar_sections(), manager.sidebar_section_order()),
            move |_, (sections, order)| {
                let Some(state) = weak.upgrade() else {
                    return;
                };
                let alike = listed_alike(&state.sections_shown.borrow(), &sections)
                    && *state.section_order.borrow() == order;
                state.sections_shown.replace(sections);
                if alike {
                    state.sync_section_states();
                } else {
                    state.queue_rebuild();
                }
            },
        );
    }

    /// The heading over the folders of `section`, or of Pinned.
    pub(super) fn section_heading(&self, section: Option<u32>) -> String {
        section
            .and_then(|id| {
                let sections = self.sections_shown.borrow();
                sections.get(id).map(|own| own.name.clone())
            })
            .unwrap_or_else(|| crate::i18n::tr("sidebar.pinned"))
    }

    pub(super) fn section_of(&self, location: &Location) -> Option<u32> {
        if self.sections_shown.borrow().is_empty() {
            return None;
        }
        self.preference_manager
            .sidebar_sections()
            .section_of(&folder_uri(location))
    }

    /// Lists `folders` under `section`, or under Pinned. Whether they are
    /// pinned, and in which order, stays with the shared bookmarks.
    pub(super) fn file_under(&self, section: Option<u32>, folders: &[Location]) -> bool {
        let uris: Vec<_> = folders
            .iter()
            .filter(|location| !is_standard_place_location(location))
            .map(folder_uri)
            .collect();
        self.preference_manager
            .edit_sidebar_sections(|sections| sections.file_under(section, &uris))
    }

    /// Moves a pinned folder below the last folder of `section`.
    fn move_to_section(self: &Rc<Self>, location: &Location, section: Option<u32>) {
        let last = self
            .listed_pins()
            .into_iter()
            .rfind(|pin| pin.section == section && pin.location != *location)
            .map(|pin| pin.location);
        self.file_under(section, std::slice::from_ref(location));
        if last.is_some() {
            self.reorder_pinned_into(location, (last.as_ref(), None), |_| {});
        }
    }

    /// Builds one of the user's sections with those of the `pins` it lists.
    pub(super) fn append_own_section(
        self: &Rc<Self>,
        own: &OwnSection,
        pins: &[ListedPin],
        cache: &Rc<FolderDragCache>,
    ) {
        let pins: Vec<_> = pins
            .iter()
            .filter(|pin| pin.section == Some(own.id))
            .cloned()
            .collect();
        self.begin_section(SidebarSection::Own(own.id));
        let section = self.append_pin_section(SidebarSection::Own(own.id), pins.len());
        let title = &section.header.title;
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        // A heading takes folders, which also works while its section is folded.
        self.accept_folders_on_heading(&section.header.toggle, Some(own.id), &pins, cache);
        self.append_pin_rows(Some(own.id), &pins, cache);
        if pins.is_empty() {
            self.widget.append(&empty_hint());
        }
        section.collect_items(&self.widget);
        self.show_rename_field(own.id, &section.header.toggle);
        self.own_sections.borrow_mut().push((own.id, section));
    }

    pub(super) fn accept_folders_on_heading(
        self: &Rc<Self>,
        toggle: &gtk::Button,
        section: Option<u32>,
        pins: &[ListedPin],
        cache: &Rc<FolderDragCache>,
    ) {
        let place = PinPlace {
            section,
            after: pins.last().map(|pin| pin.location.clone()),
            before: None,
        };
        pinned_drop::install_pin_target(self, toggle.upcast_ref(), place, cache);
    }

    /// Its folders stay pinned and show under Pinned again.
    fn remove_section(&self, id: u32) {
        self.preference_manager
            .edit_sidebar_sections(|sections| sections.remove(id));
    }

    pub(super) fn rename_section(self: &Rc<Self>, id: u32) {
        let text = self
            .preference_manager
            .sidebar_sections()
            .get(id)
            .map(|own| own.name.clone());
        if let Some(text) = text {
            self.begin_naming(SectionDraft {
                section: Some(id),
                text,
                ..SectionDraft::default()
            });
        }
    }

    pub(super) fn new_section(self: &Rc<Self>, folder: Option<Location>) {
        self.begin_naming(SectionDraft {
            folder,
            text: crate::i18n::tr("New section"),
            ..SectionDraft::default()
        });
    }

    /// The rail has no room for a name, so naming opens the full sidebar. In a
    /// window too narrow for it a new section keeps its first name.
    fn begin_naming(self: &Rc<Self>, draft: SectionDraft) {
        self.finish_naming(false);
        if self.rail.get() {
            self.set_compact(false);
        }
        if !self.rail.get() {
            self.section_draft.replace(Some(draft));
            self.queue_rebuild();
        } else if draft.section.is_none() {
            self.create_section(draft.text, draft.folder);
        }
    }

    fn create_section(self: &Rc<Self>, name: String, folder: Option<Location>) -> u32 {
        let id = self
            .preference_manager
            .edit_sidebar_sections(|sections| sections.add(name));
        if let Some(folder) = folder {
            self.move_to_section(&folder, Some(id));
        }
        id
    }

    /// Keeps the typed name. An empty one leaves a section as it was, and a
    /// new section out.
    pub(super) fn finish_naming(self: &Rc<Self>, refocus: bool) {
        let Some(draft) = self.section_draft.take() else {
            return;
        };
        let typed = draft
            .field
            .map_or(draft.text, |field| field.text().to_string());
        let named = match (draft.section, section_name(&typed)) {
            (Some(id), Some(name)) => {
                self.preference_manager
                    .edit_sidebar_sections(|sections| sections.rename(id, name));
                Some(id)
            }
            (None, Some(name)) => Some(self.create_section(name, draft.folder)),
            (section, None) => section,
        };
        if refocus {
            self.focus_section.set(named.map(SidebarSection::Own));
        }
        self.queue_rebuild();
    }

    pub(super) fn cancel_naming(self: &Rc<Self>) {
        if let Some(draft) = self.section_draft.take() {
            self.focus_section
                .set(draft.section.map(SidebarSection::Own));
            self.queue_rebuild();
        }
    }

    pub(super) fn naming_has_focus(&self) -> bool {
        self.section_draft.borrow().as_ref().is_some_and(|draft| {
            draft
                .field
                .as_ref()
                .is_some_and(|field| field.focus_child().is_some() || field.has_focus())
        })
    }

    /// Saves what was typed before a rebuild takes the field away.
    pub(super) fn hold_draft(&self) {
        if let Some(draft) = self.section_draft.borrow_mut().as_mut()
            && let Some(field) = draft.field.take()
        {
            draft.text = field.text().to_string();
            draft.cursor = Some(field.position());
        }
    }

    /// Focuses the name being typed, or the heading that was just changed.
    pub(super) fn focus_after_rebuild(&self) {
        let field = self
            .section_draft
            .borrow()
            .as_ref()
            .and_then(|draft| Some((draft.field.clone()?, draft.cursor)));
        if let Some((field, cursor)) = field {
            // Scrolling to the field wins over the earlier scroll position.
            self.pending_scroll.set(None);
            field.grab_focus();
            match cursor {
                Some(cursor) => field.set_position(cursor),
                None => field.select_region(0, -1),
            }
            return;
        }
        let focused = self.focus_section.take();
        if let Some(toggle) = focused.and_then(|section| self.section_toggle(section)) {
            toggle.grab_focus();
        }
    }

    fn show_rename_field(self: &Rc<Self>, id: u32, toggle: &gtk::Button) {
        let renaming = self
            .section_draft
            .borrow()
            .as_ref()
            .is_some_and(|draft| draft.section == Some(id));
        if renaming {
            toggle.set_visible(false);
            let field = self.naming_field();
            self.widget.insert_child_after(&field, Some(toggle));
        }
    }

    /// A new section shows as a field where it goes until named.
    pub(super) fn append_draft(self: &Rc<Self>) {
        let is_new = match self.section_draft.borrow().as_ref() {
            Some(draft) => draft.section.is_none(),
            None => return,
        };
        if is_new {
            if self.widget.first_child().is_some() {
                self.append_separator();
            }
            let field = self.naming_field();
            self.widget.append(&field);
            self.widget.append(&empty_hint());
        } else if self
            .section_draft
            .borrow()
            .as_ref()
            .is_some_and(|draft| draft.field.is_none())
        {
            // Another window removed the section being renamed.
            self.section_draft.take();
        }
    }

    fn naming_field(self: &Rc<Self>) -> gtk::Entry {
        let field = gtk::Entry::builder()
            .max_length(NAME_LIMIT as i32)
            .width_chars(1)
            .hexpand(true)
            .build();
        field.add_css_class("inline-rename");
        crate::ui::accessibility::set_label(&field, &crate::i18n::tr("Section name"));
        if let Some(draft) = self.section_draft.borrow_mut().as_mut() {
            field.set_text(&draft.text);
            draft.field = Some(field.clone());
        }
        let weak = Rc::downgrade(self);
        field.connect_activate(move |_| {
            if let Some(state) = weak.upgrade() {
                state.finish_naming(true);
            }
        });
        let focus = gtk::EventControllerFocus::new();
        let weak = Rc::downgrade(self);
        focus.connect_leave(move |focus| {
            let (Some(state), Some(field)) =
                (weak.upgrade(), focus.widget().and_downcast::<gtk::Entry>())
            else {
                return;
            };
            if state.names_in(&field) && !kept_focus_in_inactive_window(&field) {
                state.finish_naming(false);
            }
        });
        field.add_controller(focus);
        field
    }

    /// False once a rebuild has put the draft in another field.
    fn names_in(&self, field: &gtk::Entry) -> bool {
        self.section_draft
            .borrow()
            .as_ref()
            .is_some_and(|draft| draft.field.as_ref() == Some(field))
    }
}

fn empty_hint() -> gtk::Label {
    let hint = gtk::Label::new(Some(&crate::i18n::tr("Drag folders here")));
    hint.add_css_class("sidebar-section-hint");
    hint.set_xalign(0.0);
    hint.set_ellipsize(gtk::pango::EllipsizeMode::End);
    hint
}
