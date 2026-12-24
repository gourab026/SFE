// SPDX-License-Identifier: MIT

//! The standard, recent and pinned places listed in the sidebar.

use std::rc::Rc;

use gtk::prelude::*;

use crate::{app::BrowserEvent, model::Location};

use super::{
    SidebarState,
    launch::home_directory,
    network_location,
    pinned_drop::{self, PinPlace},
    places::{
        is_standard_place_location, pin_keycap, should_show_standard_place,
        sidebar_standard_place_visible, standard_place, standard_place_chord_key,
    },
    sidebar::PlaceNavigation,
    sidebar_context_menu::PlaceMenu,
    sidebar_rows::{set_sidebar_row_active, sidebar_button, sync_keycap},
    sidebar_sections::SidebarSection,
};

/// A pin the sidebar shows.
#[derive(Clone)]
pub(super) struct ListedPin {
    /// Its place in the saved pins.
    pub(super) index: usize,
    pub(super) location: Location,
    pub(super) name: String,
    /// The own section that lists it, or `None` for Pinned.
    pub(super) section: Option<u32>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct RecentAvailability {
    pub(super) platform_tracking_enabled: bool,
    pub(super) runtime_backend_supported: bool,
}

impl RecentAvailability {
    pub(super) fn from_runtime() -> Self {
        let platform_tracking_enabled =
            gtk::Settings::default().is_some_and(|settings| settings.is_gtk_recent_files_enabled());
        let runtime_backend_supported = gio::Vfs::default()
            .supported_uri_schemes()
            .iter()
            .any(|scheme| scheme.as_str().eq_ignore_ascii_case("recent"));
        Self {
            platform_tracking_enabled,
            runtime_backend_supported,
        }
    }

    pub(super) fn is_available(self) -> bool {
        self.platform_tracking_enabled && self.runtime_backend_supported
    }
}

pub(super) fn should_show_recent_place(
    show_recent: bool,
    availability: RecentAvailability,
) -> bool {
    show_recent && availability.is_available()
}

impl SidebarState {
    pub(super) fn append_static_places(self: &Rc<Self>) {
        for place in self.place_order.borrow().clone() {
            self.append_ordered_place(place);
        }
        self.append_pinned_places();
    }

    pub(super) fn append_ordered_place(self: &Rc<Self>, place: &'static str) {
        match place {
            "home" => {
                if !self.preference_manager.sidebar_show_home() {
                    return;
                }
                let location = Location::local(home_directory());
                let row = self.append_place(
                    crate::assets::icons::HOME,
                    &crate::i18n::tr("Home"),
                    location.clone(),
                );
                self.add_place_keycap(&row, crate::ui::keys::bindings::GO_HOME);
                self.attach_place_context_menu(&row, location, |state| {
                    state.preference_manager.set_sidebar_show_home(false);
                });
                self.make_place_reorderable(&row, place);
            }
            "trash" => {
                if !self.local_only && self.preference_manager.sidebar_show_trash() {
                    self.append_trash_place();
                }
            }
            "network" => {
                if self.local_only || !self.preference_manager.sidebar_show_network() {
                    return;
                }
                let location = Location::uri("network:///");
                let extra = network_location::menu_extra();
                let row = self.append_place_with_action(
                    crate::assets::icons::NETWORK,
                    &crate::i18n::tr("Network"),
                    location.clone(),
                    extra,
                );
                self.add_place_keycap(&row, crate::ui::keys::bindings::GO_NETWORK);
                let place_menu = PlaceMenu {
                    location,
                    extra: Some(extra),
                    movable: false,
                };
                self.attach_place_context_menu_with(&row, place_menu, |state| {
                    state.preference_manager.set_sidebar_show_network(false);
                });
                self.make_place_reorderable(&row, place);
            }
            "overview" => {
                if self.local_only || !self.preference_manager.sidebar_show_overview() {
                    return;
                }
                let location = Location::overview();
                let row = self.append_place(
                    crate::assets::icons::LIBRARY,
                    &crate::i18n::tr("Overview"),
                    location.clone(),
                );
                self.attach_place_context_menu(&row, location, |state| {
                    state.preference_manager.set_sidebar_show_overview(false);
                });
                self.make_place_reorderable(&row, place);
            }
            "recent" => {
                if should_show_recent_place(
                    self.preference_manager.sidebar_show_recent(),
                    self.recent_availability.get(),
                ) {
                    self.append_recent_place();
                }
            }
            _ => self.append_standard_place(place),
        }
    }

    pub(super) fn standard_place_visible(&self, id: &str) -> bool {
        sidebar_standard_place_visible(&self.preference_manager, id)
    }

    pub(super) fn append_standard_place(self: &Rc<Self>, place: &'static str) {
        if !self.standard_place_visible(place) {
            return;
        }
        if let Some((icon, name, directory)) = standard_place(place)
            && let Some(path) = glib::user_special_dir(directory)
                .filter(|path| should_show_standard_place(place, path, &home_directory()))
        {
            let row = self.append_reorderable_place(
                place,
                icon,
                &crate::i18n::tr(name),
                Location::local(path),
            );
            if let Some(step) = standard_place_chord_key(place) {
                self.add_place_keycap(&row, step);
            }
        }
    }

    /// The user's own sections, then the folders in none of them.
    pub(super) fn append_pinned_places(self: &Rc<Self>) {
        let listed = self.listed_pins();
        let cache = Rc::new(pinned_drop::FolderDragCache::new(self.local_only));
        self.append_own_sections(&listed, &cache);
        let pinned: Vec<_> = listed
            .into_iter()
            .filter(|pin| pin.section.is_none())
            .collect();
        let empty = pinned.is_empty();
        let before_section = self.widget.last_child();
        if self.widget.first_child().is_some() {
            self.append_separator();
        }
        let section = self.append_pin_section(SidebarSection::Pinned, pinned.len());
        if !self.sections_shown.borrow().is_empty() {
            self.accept_folders_on_heading(&section.header.toggle, None, &pinned, &cache);
        }
        self.append_pin_rows(None, &pinned, &cache);
        section.collect_items(&self.widget);
        self.pinned_section.replace(Some(section));
        self.sync_pinned_section_partition();
        let section = if empty {
            self.widgets_after(before_section)
        } else {
            Vec::new()
        };
        self.empty_pinned_section.replace(section);
        self.sync_empty_pinned_section();
    }

    /// One section's rows with the drop gaps around them.
    pub(super) fn append_pin_rows(
        self: &Rc<Self>,
        section: Option<u32>,
        pins: &[ListedPin],
        cache: &Rc<pinned_drop::FolderDragCache>,
    ) {
        let mut after = None;
        for pin in pins {
            let place = PinPlace {
                section,
                after: after.replace(pin.location.clone()),
                before: Some(pin.location.clone()),
            };
            pinned_drop::append_gap(self, place, cache);
            self.append_numbered_pin(pin);
        }
        let place = PinPlace {
            section,
            after,
            before: None,
        };
        pinned_drop::append_gap(self, place, cache);
    }

    /// Pins the sidebar lists, in the order of the saved pins.
    pub(super) fn listed_pins(&self) -> Vec<ListedPin> {
        self.pinned_places
            .borrow()
            .iter()
            .enumerate()
            .filter(|(_, (location, _))| !is_standard_place_location(location))
            .filter(|(_, (location, _))| !self.local_only || location.native_path().is_some())
            .map(|(index, (location, name))| ListedPin {
                index,
                location: location.clone(),
                name: name.clone(),
                section: self.section_of(location),
            })
            .collect()
    }

    fn append_numbered_pin(self: &Rc<Self>, pin: &ListedPin) {
        let ordinal = self.visible_pins.borrow().len();
        self.visible_pins.borrow_mut().push(pin.location.clone());
        let row = self.append_pinned_place(pin.index, &pin.name, pin.location.clone());
        if let Some(keycap) = pin_keycap(ordinal).and_then(|keycap| self.add_keycap(&row, &keycap))
        {
            sync_keycap(&keycap, self.keycaps_shown.get() && !self.rail.get());
        }
    }

    /// The empty Pinned section's widgets, shown only while files are dragged.
    fn widgets_after(
        &self,
        before_section: Option<gtk::Widget>,
    ) -> Vec<glib::WeakRef<gtk::Widget>> {
        let first = match before_section {
            Some(widget) => widget.next_sibling(),
            None => self.widget.first_child(),
        };
        std::iter::successors(first, gtk::Widget::next_sibling)
            .map(|widget| widget.downgrade())
            .collect()
    }

    /// With nothing pinned, the Pinned section is only a drop target, so it
    /// shows just while files are dragged over the sidebar.
    pub(in crate::ui) fn set_file_drag_over(&self, over: bool) {
        self.file_drag_over.set(over);
        self.sync_empty_pinned_section();
    }

    /// Applies the drag state to the empty section's widgets.
    pub(super) fn sync_empty_pinned_section(&self) {
        let over = self.file_drag_over.get();
        for widget in self.empty_pinned_section.borrow().iter() {
            if let Some(widget) = widget.upgrade() {
                widget.set_visible(over);
            }
        }
    }

    pub(super) fn append_recent_place(self: &Rc<Self>) {
        let location = Location::uri("recent:///");
        let row = sidebar_button(crate::assets::icons::CLOCK, &crate::i18n::tr("Recent"));
        crate::ui::accessibility::set_description(&row, Some("recent:///"));
        self.add_place_keycap(&row, crate::ui::keys::bindings::GO_RECENT);
        self.bind_place_row(&row, location.clone(), PlaceNavigation::Direct);
        self.attach_place_context_menu(&row, location, |state| {
            state.preference_manager.set_sidebar_show_recent(false);
        });
        self.append_sidebar_row(&row);
        self.make_place_reorderable(&row, "recent");
    }

    pub(super) fn append_pinned_place(
        self: &Rc<Self>,
        index: usize,
        name: &str,
        location: Location,
    ) -> gtk::Button {
        let row = self.append_place(crate::assets::icons::FOLDER, name, location.clone());
        row.add_css_class("sidebar-pinned-row");
        self.make_pinned_row_reorderable(&row, index);
        let unpinned_location = location.clone();
        let place_menu = PlaceMenu {
            location,
            extra: None,
            movable: true,
        };
        self.attach_place_context_menu_with(&row, place_menu, move |state| {
            state.unpin_location(&unpinned_location);
        });
        row
    }

    pub(super) fn event_changes_active_place(event: &BrowserEvent) -> bool {
        matches!(
            event,
            BrowserEvent::Reset
                | BrowserEvent::ColumnAdded { .. }
                | BrowserEvent::ColumnsTruncated { .. }
                | BrowserEvent::ColumnsRelocated { .. }
                | BrowserEvent::FocusChanged { .. }
                // A clicked place is highlighted before validation; a rejection
                // leaves the previous location open, including while a mount runs.
                | BrowserEvent::LocationNavigationRejected { .. }
        )
    }

    pub(super) fn sync_active_place(&self) {
        let active = self.browser.active_location();
        let rows = self.place_rows.borrow();
        let selected = rows
            .iter()
            .position(|(location, row)| {
                active.as_ref() == Some(location) && row.has_css_class("active")
            })
            .or_else(|| {
                rows.iter()
                    .position(|(location, _)| active.as_ref() == Some(location))
            });
        for (index, (_, row)) in rows.iter().enumerate() {
            set_sidebar_row_active(row, selected == Some(index));
        }
        drop(rows);
        self.sync_pinned_section_partition();
    }

    #[cfg(test)]
    pub(in crate::ui) fn places_for_test(&self) -> gtk::Box {
        self.widget.clone()
    }

    pub(in crate::ui) fn focus_active_place(&self) -> bool {
        let rows = self.place_rows.borrow();
        rows.iter()
            .find(|(_, row)| row.has_css_class("active"))
            .or_else(|| rows.first())
            .is_some_and(|(_, row)| row.grab_focus())
    }

    /// Pinned places in sidebar display order, excluding rows the sidebar hides.
    pub(in crate::ui) fn visible_pins(&self) -> Vec<Location> {
        self.visible_pins.borrow().clone()
    }
}
