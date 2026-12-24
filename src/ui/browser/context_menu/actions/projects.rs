// SPDX-License-Identifier: MIT

//! "Add to project": keeps the clicked items in a project, by reference.

use std::rc::Rc;

use gtk::{gio, prelude::*};

use super::{ActionMenuSection, refresh_presentation};
use crate::{
    assets::icons,
    i18n::tr,
    model::Location,
    services::projects::Item,
    ui::{
        browser::{BrowserView, ViewState, paths::is_trash_location},
        projects::{self, Start},
    },
};

const GROUP: &str = "project";

/// Holds the submenu while it is offered, after the custom actions.
pub(super) struct ProjectRow {
    holder: gio::Menu,
    pub(super) actions: gio::SimpleActionGroup,
}

impl ProjectRow {
    pub(super) fn new(popover: &gtk::PopoverMenu, root: &gio::Menu) -> Self {
        let row = Self {
            holder: gio::Menu::new(),
            actions: gio::SimpleActionGroup::new(),
        };
        root.append_section(None, &row.holder);
        popover.insert_action_group(GROUP, Some(&row.actions));
        row
    }

    fn clear(&self) {
        self.holder.remove_all();
        for name in self.actions.list_actions() {
            self.actions.remove_action(&name);
        }
    }
}

impl ActionMenuSection {
    /// Offers the projects for `targets`, given with whether each is a folder.
    /// `tabs` also offers to start a project from the open tabs.
    pub(in crate::ui::browser::context_menu) fn offer_projects<'a>(
        &self,
        state: &Rc<ViewState>,
        targets: impl IntoIterator<Item = (&'a Location, bool)>,
        tabs: bool,
    ) {
        self.projects.clear();
        let items: Vec<_> = targets
            .into_iter()
            .filter(|(location, _)| !is_trash_location(location))
            .filter_map(|(location, folder)| Item::for_location(location, folder))
            .collect();
        if items.is_empty() || state.browser.is_chooser_mode() {
            return;
        }
        let submenu = gio::Menu::new();
        submenu.append_section(None, &self.project_list(state, &items));
        submenu.append_section(None, &self.new_project_section(state, items, tabs));
        let item = gio::MenuItem::new_submenu(Some(&tr("Add to project")), &submenu);
        item.set_icon(&gio::ThemedIcon::new(icons::FOLDER_PLUS));
        self.projects.holder.append_item(&item);
        refresh_presentation(&self.popover, &self.navigation);
    }

    fn project_list(&self, state: &Rc<ViewState>, items: &[Item]) -> gio::Menu {
        let list = gio::Menu::new();
        for (index, project) in projects::all().iter().enumerate() {
            let (id, items) = (project.id.clone(), items.to_vec());
            let overlay = state.overlay.downgrade();
            let action = self.project_action(&format!("add-{index}"), move || {
                if let Some(overlay) = overlay.upgrade() {
                    projects::add_with_notice(overlay.upcast_ref(), &id, items.clone());
                }
            });
            let item = gio::MenuItem::new(Some(&project.name.replace('_', "__")), Some(&action));
            let icon = projects::icon_name_of(&project.id);
            item.set_icon(&gio::ThemedIcon::new(icon));
            list.append_item(&item);
        }
        list
    }

    fn new_project_section(
        &self,
        state: &Rc<ViewState>,
        items: Vec<Item>,
        tabs: bool,
    ) -> gio::Menu {
        let section = gio::Menu::new();
        let weak = Rc::downgrade(state);
        let action = self.project_action("new", move || {
            if let Some(state) = weak.upgrade() {
                projects::show_new(&BrowserView { state }, Start::Empty, items.clone());
            }
        });
        section.append(Some(&tr("New project…")), Some(&action));
        if tabs {
            let weak = Rc::downgrade(state);
            let action = self.project_action("from-tabs", move || {
                if let Some(state) = weak.upgrade() {
                    projects::show_new(&BrowserView { state }, Start::Tabs, Vec::new());
                }
            });
            section.append(Some(&tr("Save tabs as project…")), Some(&action));
        }
        section
    }

    /// Registers `run` for after the menu has closed and returns its full action name.
    fn project_action(&self, name: &str, run: impl Fn() + 'static) -> String {
        let action = gio::SimpleAction::new(name, None);
        let (dispatch, run) = (self.dispatch.clone(), Rc::new(run));
        action.connect_activate(move |_, _| {
            let run = run.clone();
            dispatch.defer(move || run());
        });
        self.projects.actions.add_action(&action);
        format!("{GROUP}.{name}")
    }
}
