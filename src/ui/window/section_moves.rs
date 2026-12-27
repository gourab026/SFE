// SPDX-License-Identifier: MIT

//! The order of the sidebar's sections: building them in it, and moving one by
//! dragging its heading, from its menu or with the keyboard.

use std::rc::Rc;

use gtk::{gdk, prelude::*};

use super::{
    SidebarState,
    pinned_drop::{self, Dragged, FolderDragCache},
    sidebar::install_drag,
    sidebar_drop_feedback::row_gap,
    sidebar_sections::SidebarSection,
};
use crate::ui::preferences::section_order::new_section_index;

#[cfg(test)]
mod tests;

const SECTION_DRAG_PREFIX: &str = "section:";
/// The places between the sections, where a dragged section can go.
const SECTION_GAP_CLASS: &str = "sidebar-section-gap";

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum BuildStage {
    /// Only what needs no answer from other programs.
    BeforeFirstPaint,
    Complete,
}

impl SidebarState {
    pub(super) fn append_sections(self: &Rc<Self>, stage: BuildStage) {
        let own = self.preference_manager.sidebar_sections();
        let order = self.preference_manager.sidebar_section_order();
        self.sections_shown.replace(own.clone());
        self.section_order.replace(order.clone());
        self.sections_built.borrow_mut().clear();
        let pins = self.listed_pins();
        let cache = Rc::new(FolderDragCache::new(self.local_only));
        let (above, below) = order.split_at(new_section_index(&order));
        let append = |section: &SidebarSection| match *section {
            SidebarSection::Own(id) => {
                if let Some(own) = own.get(id) {
                    self.append_own_section(own, &pins, &cache);
                }
            }
            SidebarSection::Pinned => self.append_pinned_section(&pins, &cache),
            _ if stage == BuildStage::BeforeFirstPaint => {}
            SidebarSection::Devices => self.append_devices(),
            SidebarSection::Projects => self.append_projects(),
            SidebarSection::Tags => self.append_tags(),
        };
        above.iter().for_each(append);
        self.append_draft();
        below.iter().for_each(append);
        self.append_section_gap();
        self.sync_pinned_section_partition();
    }

    /// Everything appended from here on belongs to `section`.
    pub(super) fn begin_section(&self, section: SidebarSection) {
        if self.widget.first_child().is_some() {
            self.append_separator();
        }
        self.append_section_gap();
        self.sections_built.borrow_mut().push(section);
    }

    fn append_section_gap(&self) {
        let gap = row_gap(None);
        gap.add_css_class(SECTION_GAP_CLASS);
        self.widget.append(&gap);
    }

    /// The file chooser has the same order but does not change it.
    pub(super) fn make_section_movable(
        self: &Rc<Self>,
        toggle: &gtk::Button,
        section: SidebarSection,
    ) {
        if self.local_only {
            return;
        }
        install_drag(
            toggle,
            Dragged::Section(section),
            format!("{SECTION_DRAG_PREFIX}{}", section.key()),
            self.drop_feedback.clone(),
        );
        self.attach_section_menu(toggle, section);
    }

    /// Those with a heading on screen, from top to bottom.
    fn sections_on_screen(&self) -> Vec<SidebarSection> {
        let pinned_is_hidden = !self.empty_pinned_section.borrow().is_empty();
        self.sections_built
            .borrow()
            .iter()
            .copied()
            .filter(|section| *section != SidebarSection::Pinned || !pinned_is_hidden)
            .collect()
    }

    pub(super) fn can_move_section(&self, section: SidebarSection, down: bool) -> bool {
        next_after_step(&self.sections_on_screen(), section, down).is_some()
    }

    pub(super) fn move_section(&self, section: SidebarSection, down: bool) {
        let Some(next) = next_after_step(&self.sections_on_screen(), section, down) else {
            return;
        };
        if self.preference_manager.move_sidebar_section(section, next) {
            self.focus_section.set(Some(section));
        }
    }

    /// The gap nearest to `y`, and the section below it.
    fn section_gap_at(&self, y: f64) -> Option<(Option<SidebarSection>, gtk::Widget)> {
        let built = self.sections_built.borrow();
        let children = std::iter::successors(self.widget.first_child(), gtk::Widget::next_sibling);
        children
            .filter(|child| child.has_css_class(SECTION_GAP_CLASS))
            .enumerate()
            .filter(|(_, gap)| gap.is_visible())
            .filter_map(|(index, gap)| {
                let bounds = gap.compute_bounds(&self.widget)?;
                let centre = f64::from(bounds.y() + bounds.height() / 2.0);
                Some(((centre - y).abs(), (built.get(index).copied(), gap)))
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
        let section = payload
            .strip_prefix(SECTION_DRAG_PREFIX)
            .and_then(SidebarSection::from_key);
        let (Some(section), Some((next, _))) = (section, self.section_gap_at(y)) else {
            return false;
        };
        self.preference_manager.move_sidebar_section(section, next);
        true
    }

    /// The section whose heading has the keyboard focus.
    pub(super) fn focused_section(&self) -> Option<SidebarSection> {
        self.section_toggles()
            .into_iter()
            .find(|(_, toggle)| toggle.has_focus())
            .map(|(section, _)| section)
    }

    pub(super) fn section_toggle(&self, section: SidebarSection) -> Option<gtk::Button> {
        self.section_toggles()
            .into_iter()
            .find(|(built, _)| *built == section)
            .map(|(_, toggle)| toggle)
    }

    fn section_toggles(&self) -> Vec<(SidebarSection, gtk::Button)> {
        let own = self.own_sections.borrow();
        let own = own
            .iter()
            .map(|(id, section)| (SidebarSection::Own(*id), section.header.toggle.clone()));
        let pinned = self.pinned_section.borrow();
        let pinned = pinned
            .iter()
            .map(|section| (SidebarSection::Pinned, section.header.toggle.clone()));
        let mut toggles: Vec<_> = own.chain(pinned).collect();
        for (section, built) in [
            (SidebarSection::Devices, &self.devices_section),
            (SidebarSection::Projects, &self.projects_section),
            (SidebarSection::Tags, &self.tags_section),
        ] {
            if let Some(built) = built.borrow().as_ref() {
                toggles.push((section, built.header.toggle.clone()));
            }
        }
        toggles
    }
}

/// The section that `section` ends up above when it moves past its neighbour, `None`
/// inside when that is the end. `None` when there is no neighbour to pass.
fn next_after_step(
    shown: &[SidebarSection],
    section: SidebarSection,
    down: bool,
) -> Option<Option<SidebarSection>> {
    let index = shown.iter().position(|listed| *listed == section)?;
    if down {
        (index + 1 < shown.len()).then(|| shown.get(index + 2).copied())
    } else {
        Some(Some(*shown.get(index.checked_sub(1)?)?))
    }
}

/// Dragging a heading reorders the sections. The whole sidebar takes the drop,
/// at the nearest place between two sections.
pub(super) fn install_section_drop(state: &Rc<SidebarState>) {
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
