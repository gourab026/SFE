// SPDX-License-Identifier: MIT

//! The menus of the section headings, which also make and fill the user's own.

use std::{cell::OnceCell, rc::Rc};

use gtk::{gdk, prelude::*};

use crate::{
    assets::icons,
    model::Location,
    ui::{
        accessibility::describe_menu_item,
        browser::PinStatus,
        keys::{self, Keys, Shown, bindings::*},
        shortcut_reference::follow_keys,
    },
};

use super::super::{
    SidebarState,
    pinned_drop::can_pin,
    section_moves::install_section_drop,
    sidebar_context_menu::{sidebar_context_option, titled_context_option},
    sidebar_devices::is_network_share,
    sidebar_pins::pin_status,
    sidebar_popover::{context_popover, open_on_secondary_click, popdown},
    sidebar_sections::SidebarSection,
};

fn section_menu_box() -> gtk::Box {
    let menu = crate::ui::accessibility::menu_box();
    menu.add_css_class("folder-context-menu");
    menu
}

fn menu_separator() -> gtk::Separator {
    gtk::Separator::new(gtk::Orientation::Horizontal)
}

/// Shows the key that does the same from the section's heading.
fn option_with_key(icon: &str, label: &'static str, key: Shown) -> gtk::Button {
    let option = sidebar_context_option(icon, label, false);
    let Some(row) = option.child().and_downcast::<gtk::Box>() else {
        return option;
    };
    let shortcut = gtk::Label::new(None);
    shortcut.add_css_class("item-context-shortcut");
    row.append(&shortcut);
    let weak = option.downgrade();
    follow_keys(&shortcut, move |shortcut| {
        let text = keys::label(&Keys::One(key));
        shortcut.set_text(&text);
        if let Some(option) = weak.upgrade() {
            describe_menu_item(&option, &crate::i18n::tr(label), &text);
        }
    });
    option
}

fn append_end_icon(option: &gtk::Button, icon: &str) {
    if let Some(row) = option.child().and_downcast::<gtk::Box>() {
        row.append(&crate::assets::primary_icon(icon, 14));
    }
}

impl SidebarState {
    /// The menu of a heading. Only the user's own sections can be renamed, filled
    /// from here and removed.
    pub(in crate::ui::window) fn attach_section_menu(
        self: &Rc<Self>,
        toggle: &gtk::Button,
        section: SidebarSection,
    ) {
        let menu = section_menu_box();
        let popover = context_popover(toggle, &menu);
        let own = match section {
            SidebarSection::Own(id) => Some(id),
            _ => None,
        };
        if let Some(id) = own {
            self.append_own_options(&menu, &popover, id);
        }
        self.append_move_options(&menu, &popover, section);
        menu.append(&menu_separator());
        let new = sidebar_context_option(icons::PLUS, "New section", false);
        menu.append(&new);
        self.connect_state_item(&new, &popover, |state| state.new_section(None));
        if let Some(id) = own {
            let remove = sidebar_context_option(icons::X, "Remove section", false);
            menu.append(&remove);
            self.connect_state_item(&remove, &popover, move |state| state.remove_section(id));
        }
        open_on_secondary_click(toggle, &popover);
    }

    fn append_own_options(self: &Rc<Self>, menu: &gtk::Box, popover: &gtk::Popover, id: u32) {
        let rename = option_with_key(icons::PENCIL, "Rename section", RENAME.shown());
        let add = sidebar_context_option(icons::FOLDER_PLUS, "Add this folder", false);
        menu.append(&rename);
        menu.append(&add);
        menu.append(&menu_separator());
        self.connect_state_item(&rename, popover, move |state| state.rename_section(id));
        self.connect_state_item(&add, popover, move |state| state.add_open_folder(id));
        let weak = Rc::downgrade(self);
        popover.connect_show(move |_| {
            let addable = weak
                .upgrade()
                .is_some_and(|state| state.open_folder_to_add(id).is_some());
            add.set_sensitive(addable);
        });
    }

    fn append_move_options(
        self: &Rc<Self>,
        menu: &gtk::Box,
        popover: &gtk::Popover,
        section: SidebarSection,
    ) {
        let up = option_with_key(icons::ARROW_UP, "Move up", SECTION_UP.shown());
        let down = option_with_key(icons::ARROW_DOWN, "Move down", SECTION_DOWN.shown());
        for (option, down) in [(up, false), (down, true)] {
            menu.append(&option);
            self.connect_state_item(&option, popover, move |state| {
                state.move_section(section, down)
            });
            let weak = Rc::downgrade(self);
            popover.connect_show(move |_| {
                let movable = weak
                    .upgrade()
                    .is_some_and(|state| state.can_move_section(section, down));
                option.set_sensitive(movable);
            });
        }
    }

    /// The folder open in this tab, when `section` can list it and does not yet.
    fn open_folder_to_add(&self, section: u32) -> Option<Location> {
        let location = self.browser.active_location()?;
        let folder = location.native_path().is_some() || is_network_share(&location);
        let pinnable = can_pin(&location, self.local_only)
            && pin_status(&self.pinned_places.borrow(), &location) != PinStatus::Unavailable;
        let listed = pin_status(&self.pinned_places.borrow(), &location) == PinStatus::Pinned
            && self.section_of(&location) == Some(section);
        (folder && pinnable && !listed).then_some(location)
    }

    fn add_open_folder(self: &Rc<Self>, section: u32) {
        let Some(location) = self.open_folder_to_add(section) else {
            return;
        };
        if pin_status(&self.pinned_places.borrow(), &location) == PinStatus::Pinned {
            self.move_to_section(&location, Some(section));
            return;
        }
        self.pin_location(location.clone(), location.display_name());
        self.file_under(Some(section), &[location]);
    }

    /// Opens the list of sections beside `option` in a pinned folder's menu.
    pub(in crate::ui::window) fn connect_section_choices(
        self: &Rc<Self>,
        option: &gtk::Button,
        menu: &gtk::Popover,
        location: Location,
    ) {
        append_end_icon(option, icons::CHEVRON_RIGHT);
        option.update_property(&[gtk::accessible::Property::HasPopup(true)]);
        let choices: OnceCell<glib::WeakRef<gtk::Popover>> = OnceCell::new();
        let weak = Rc::downgrade(self);
        let menu = menu.downgrade();
        option.connect_clicked(move |option| {
            let Some(state) = weak.upgrade() else { return };
            let choices = choices.get_or_init(|| {
                state
                    .section_choices(option, &menu, location.clone())
                    .downgrade()
            });
            if let Some(choices) = choices.upgrade() {
                choices.popup();
            }
        });
    }

    fn section_choices(
        self: &Rc<Self>,
        option: &gtk::Button,
        menu: &glib::WeakRef<gtk::Popover>,
        location: Location,
    ) -> gtk::Popover {
        let content = section_menu_box();
        let popover = context_popover(option, &content);
        popover.set_position(gtk::PositionType::Right);
        let current = self.section_of(&location);
        let sections = self.sections_shown.borrow().clone();
        let listed = sections.0.iter().map(|own| Some(own.id)).chain([None]);
        for section in listed {
            let name = self.section_heading(section);
            let choice = titled_context_option(icons::FOLDER_INPUT, &name, false);
            if section == current {
                append_end_icon(&choice, icons::CHECK);
                describe_menu_item(&choice, &name, &crate::i18n::tr("Current section"));
            }
            let target = location.clone();
            self.connect_section_choice(&choice, menu, move |state| {
                if section != current {
                    state.move_to_section(&target, section);
                }
            });
            content.append(&choice);
        }
        content.append(&menu_separator());
        let new = sidebar_context_option(icons::PLUS, "New section", false);
        self.connect_section_choice(&new, menu, move |state| {
            state.new_section(Some(location.clone()));
        });
        content.append(&new);
        popover
    }

    /// Closing the folder's menu closes the list of sections with it.
    fn connect_section_choice(
        self: &Rc<Self>,
        choice: &gtk::Button,
        menu: &glib::WeakRef<gtk::Popover>,
        action: impl Fn(&Rc<Self>) + 'static,
    ) {
        let weak = Rc::downgrade(self);
        let menu = menu.clone();
        choice.connect_clicked(move |choice| {
            if let Some(popover) = choice
                .ancestor(gtk::Popover::static_type())
                .and_downcast::<gtk::Popover>()
            {
                popover.popdown();
            }
            popdown(&menu);
            if let Some(state) = weak.upgrade() {
                action(&state);
            }
        });
    }

    fn open_blank_menu(self: &Rc<Self>, shell: &gtk::Box, x: f64, y: f64) {
        let existing = self.blank_menu.borrow().clone();
        let popover = existing.unwrap_or_else(|| {
            let menu = section_menu_box();
            let new = sidebar_context_option(icons::PLUS, "New section", false);
            menu.append(&new);
            let popover = context_popover(shell, &menu);
            self.connect_state_item(&new, &popover, |state| state.new_section(None));
            self.blank_menu.replace(Some(popover.clone()));
            popover
        });
        let point = gtk::graphene::Point::new(x as f32, y as f32);
        let Some(point) = self.widget.compute_point(shell, &point) else {
            return;
        };
        popover.set_pointing_to(Some(&gdk::Rectangle::new(
            point.x().round() as i32,
            point.y().round() as i32,
            1,
            1,
        )));
        popover.popup();
    }
}

/// The menu of the sidebar's blank area and the reordering of sections. The
/// file chooser shows the sections but leaves changing them to the app.
pub(in crate::ui::window) fn install(state: &Rc<SidebarState>, shell: &gtk::Box) {
    if state.local_only {
        return;
    }
    install_section_drop(state);
    let click = gtk::GestureClick::new();
    click.set_button(3);
    let weak_state = Rc::downgrade(state);
    let weak_shell = shell.downgrade();
    click.connect_pressed(move |gesture, _, x, y| {
        let (Some(state), Some(shell)) = (weak_state.upgrade(), weak_shell.upgrade()) else {
            return;
        };
        gesture.set_state(gtk::EventSequenceState::Claimed);
        state.open_blank_menu(&shell, x, y);
    });
    state.widget.add_controller(click);
}
