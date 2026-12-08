// SPDX-License-Identifier: MIT

//! The sidebar's Tags section: one row per colour in use, opening the
//! listing of every item with that colour.

use std::rc::Rc;

use gtk::prelude::*;

use super::{
    SidebarState,
    sidebar::PlaceNavigation,
    sidebar_rows::sidebar_button,
    sidebar_sections::{CollapsibleSection, SidebarSection},
};
use crate::{model::Location, ui::tag_colours};

impl SidebarState {
    pub(super) fn append_tags(self: &Rc<Self>) {
        let in_use = if self.local_only {
            tag_colours::ColourSet::default()
        } else {
            tag_colours::in_use()
        };
        self.tags_shown.set(in_use);
        if in_use.is_empty() {
            return;
        }
        if self.widget.first_child().is_some() {
            self.append_separator();
        }
        let section = self.append_tags_section();
        for colour in in_use.iter() {
            let Some(location) = Location::tag_view(colour.id()) else {
                continue;
            };
            let row = sidebar_button(
                crate::assets::icons::TAG_DOT,
                &crate::i18n::tr(colour.name()),
            );
            if let Some(image) = row
                .child()
                .and_then(|content| content.first_child())
                .and_downcast::<gtk::Image>()
            {
                crate::assets::set_custom_colored_icon(
                    &image,
                    crate::assets::icons::TAG_DOT,
                    tag_colours::hex(colour),
                );
            }
            row.add_css_class("sidebar-tag-row");
            self.bind_place_row(&row, location, PlaceNavigation::Direct);
            self.append_sidebar_row(&row);
        }
        let count = section.collect_rows(&self.widget);
        section.header.set_item_count(count);
        section.apply_state(
            self.section_collapsed(SidebarSection::Tags),
            self.rail.get(),
        );
        self.tags_section.replace(Some(section));
    }

    fn append_tags_section(self: &Rc<Self>) -> CollapsibleSection {
        let header = self.append_section_header(SidebarSection::Tags);
        let (revealer, rows) =
            self.append_section_revealer(self.section_collapsed(SidebarSection::Tags));
        CollapsibleSection {
            header,
            revealer,
            rows,
        }
    }
}

/// Rebuilds the sidebar when a colour comes into or goes out of use, and
/// reloads an open colour listing whose items changed.
pub(super) fn follow_tag_changes(state: &Rc<SidebarState>) {
    let weak = Rc::downgrade(state);
    tag_colours::connect_list_changed(move |touched| {
        let Some(state) = weak.upgrade() else {
            return false;
        };
        if !state.local_only && tag_colours::in_use() != state.tags_shown.get() {
            state.queue_rebuild();
        }
        for colour in touched.iter() {
            if let Some(location) = Location::tag_view(colour.id()) {
                state.browser.refresh_columns_at(&location);
            }
        }
        true
    });
}
