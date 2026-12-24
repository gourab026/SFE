// SPDX-License-Identifier: MIT

//! The user's own sidebar sections: listing pinned folders under them, naming
//! them in place, and moving sections and folders around.

use std::rc::Rc;

use gtk::{gdk, prelude::*};

use crate::{
    model::Location,
    ui::{
        collection_edit::kept_focus_in_inactive_window,
        preferences::{
            PreferenceManager,
            own_sections::{NAME_LIMIT, OwnSection, OwnSections, section_name},
        },
    },
};

use super::{
    SidebarState,
    pinned_drop::{self, Dragged, FolderDragCache, PinPlace},
    places::is_standard_place_location,
    sidebar::install_drag,
    sidebar_drop_feedback::row_gap,
    sidebar_places::ListedPin,
    sidebar_sections::{PinnedSection, SidebarSection},
};

mod menus;
#[cfg(test)]
mod tests;

pub(super) use menus::install;

const SECTION_DRAG_PREFIX: &str = "section:";
/// The places between the sections, where a dragged section can go.
const SECTION_GAP_CLASS: &str = "sidebar-section-gap";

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
    pub(super) fn follow_own_sections(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.preference_manager.bind_preference(
            &self.widget,
            PreferenceManager::sidebar_sections,
            move |_, sections| {
                let Some(state) = weak.upgrade() else {
                    return;
                };
                let alike = listed_alike(&state.sections_shown.borrow(), &sections);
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

    /// Builds the user's sections, with the field for one being named.
    pub(super) fn append_own_sections(
        self: &Rc<Self>,
        pins: &[ListedPin],
        cache: &Rc<FolderDragCache>,
    ) {
        let sections = self.preference_manager.sidebar_sections();
        self.sections_shown.replace(sections.clone());
        for own in &sections.0 {
            let listed: Vec<_> = pins
                .iter()
                .filter(|pin| pin.section == Some(own.id))
                .cloned()
                .collect();
            self.append_own_section(own, &listed, cache);
        }
        self.append_draft();
        if !sections.is_empty() {
            self.append_section_gap();
        }
    }

    fn append_own_section(
        self: &Rc<Self>,
        own: &OwnSection,
        pins: &[ListedPin],
        cache: &Rc<FolderDragCache>,
    ) {
        if self.widget.first_child().is_some() {
            self.append_separator();
        }
        self.append_section_gap();
        let section = self.append_pin_section(SidebarSection::Own(own.id), pins.len());
        let title = &section.header.title;
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        self.install_heading_controls(&section, own.id, pins, cache);
        self.append_pin_rows(Some(own.id), pins, cache);
        if pins.is_empty() {
            self.widget.append(&empty_hint());
        }
        section.collect_items(&self.widget);
        self.show_rename_field(own.id, &section.header.toggle);
        self.own_sections.borrow_mut().push((own.id, section));
    }

    fn append_section_gap(&self) {
        let gap = row_gap(None);
        gap.add_css_class(SECTION_GAP_CLASS);
        self.widget.append(&gap);
    }

    /// A heading takes folders, which also works while its section is folded.
    /// The file chooser lists the sections but does not edit them.
    fn install_heading_controls(
        self: &Rc<Self>,
        section: &PinnedSection,
        id: u32,
        pins: &[ListedPin],
        cache: &Rc<FolderDragCache>,
    ) {
        let toggle = &section.header.toggle;
        self.accept_folders_on_heading(toggle, Some(id), pins, cache);
        if self.local_only {
            return;
        }
        install_drag(
            toggle,
            Dragged::Section(id),
            format!("{SECTION_DRAG_PREFIX}{id}"),
            self.drop_feedback.clone(),
        );
        self.attach_section_menu(toggle, id);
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

    /// The place nearest to `y` where a dragged section can go.
    fn section_gap_at(&self, y: f64) -> Option<(usize, gtk::Widget)> {
        let children = std::iter::successors(self.widget.first_child(), gtk::Widget::next_sibling);
        children
            .filter(|child| child.has_css_class(SECTION_GAP_CLASS))
            .enumerate()
            .filter_map(|(index, gap)| {
                let bounds = gap.compute_bounds(&self.widget)?;
                let centre = f64::from(bounds.y() + bounds.height() / 2.0);
                Some(((centre - y).abs(), (index, gap)))
            })
            .min_by(|(left, _), (right, _)| left.total_cmp(right))
            .map(|(_, place)| place)
    }

    fn show_section_gap(&self, y: f64) -> gdk::DragAction {
        let Some((_, gap)) = self.section_gap_at(y) else {
            return gdk::DragAction::empty();
        };
        self.drop_feedback.enter(&gap);
        self.drop_feedback.pin(&gap);
        gdk::DragAction::MOVE
    }

    fn drop_section(&self, payload: &str, y: f64) -> bool {
        self.drop_feedback.reset();
        let id = payload
            .strip_prefix(SECTION_DRAG_PREFIX)
            .and_then(|id| id.parse().ok());
        let (Some(id), Some((boundary, _))) = (id, self.section_gap_at(y)) else {
            return false;
        };
        self.preference_manager
            .edit_sidebar_sections(|sections| sections.move_to(id, boundary));
        true
    }

    pub(super) fn move_section(&self, id: u32, down: bool) {
        let moved = self
            .preference_manager
            .edit_sidebar_sections(|sections| sections.move_by_one(id, down));
        if moved {
            self.focus_section.set(Some(id));
        }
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
            self.focus_section.set(named);
        }
        self.queue_rebuild();
    }

    pub(super) fn cancel_naming(self: &Rc<Self>) {
        if let Some(draft) = self.section_draft.take() {
            self.focus_section.set(draft.section);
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

    /// The own section whose heading has the keyboard focus.
    pub(super) fn focused_section(&self) -> Option<u32> {
        self.own_sections
            .borrow()
            .iter()
            .find(|(_, section)| section.header.toggle.has_focus())
            .map(|(id, _)| *id)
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
        let Some(id) = self.focus_section.take() else {
            return;
        };
        let sections = self.own_sections.borrow();
        if let Some((_, section)) = sections.iter().find(|(own, _)| *own == id) {
            section.header.toggle.grab_focus();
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

    /// A new section shows as a field below the other sections until named.
    fn append_draft(self: &Rc<Self>) {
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

/// Dragging a heading reorders the sections. The whole sidebar takes the drop,
/// at the nearest place between two sections.
fn install_section_drop(state: &Rc<SidebarState>) {
    let target = gtk::DropTarget::new(String::static_type(), gdk::DragAction::MOVE);
    target.set_propagation_phase(gtk::PropagationPhase::Capture);
    target.connect_accept(|_, drop| pinned_drop::dragged_section(drop).is_some());
    let weak = Rc::downgrade(state);
    let hover = move |y: f64| {
        weak.upgrade()
            .map_or(gdk::DragAction::empty(), |state| state.show_section_gap(y))
    };
    let enter = hover.clone();
    target.connect_enter(move |_, _, y| enter(y));
    target.connect_motion(move |_, _, y| hover(y));
    let feedback = state.drop_feedback.clone();
    target.connect_leave(move |_| feedback.reset());
    let weak = Rc::downgrade(state);
    target.connect_drop(move |_, value, _, y| {
        let (Some(state), Ok(payload)) = (weak.upgrade(), value.get::<String>()) else {
            return false;
        };
        state.drop_section(&payload, y)
    });
    state.widget.add_controller(target);
}
