// SPDX-License-Identifier: MIT

//! "New from Template", beside New File: one entry per file in the Templates folder.

use std::{cell::RefCell, path::Path, rc::Rc};

use gtk::{gio, glib, prelude::*};

use super::{ActionMenuSection, refresh_presentation};
use crate::{
    assets::icons,
    model::Location,
    services::templates::{self, Templates},
    ui::browser::ViewState,
};

const GROUP: &str = "template";

thread_local! {
    /// What the folder held last time, so the menu opens without waiting for the disk.
    static KNOWN: RefCell<Templates> = RefCell::default();
}

/// Holds the submenu while it is offered, at the end of the menu's creation rows.
pub(super) struct TemplateRow {
    holder: gio::Menu,
    pub(super) actions: gio::SimpleActionGroup,
}

impl TemplateRow {
    pub(super) fn new(popover: &gtk::PopoverMenu, creation: Option<&gio::Menu>) -> Self {
        let row = Self {
            holder: gio::Menu::new(),
            actions: gio::SimpleActionGroup::new(),
        };
        if let Some(creation) = creation {
            creation.append_section(None, &row.holder);
        }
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

/// Where a template's copy goes.
#[derive(Clone)]
struct Target {
    state: std::rc::Weak<ViewState>,
    depth: usize,
    folder: Location,
}

impl ActionMenuSection {
    /// Offers the templates for `folder`, or none where nothing can be created.
    pub(in crate::ui::browser::context_menu) fn offer_templates(
        self: &Rc<Self>,
        state: &Rc<ViewState>,
        depth: usize,
        folder: Option<Location>,
    ) {
        self.templates.clear();
        let Some(folder) = folder else {
            return;
        };
        let target = Target {
            state: Rc::downgrade(state),
            depth,
            folder,
        };
        let known = KNOWN.with_borrow(Clone::clone);
        self.show_templates(&known, &target);
        let epoch = self.provider_epoch.get();
        let weak = Rc::downgrade(self);
        glib::MainContext::default().spawn_local(async move {
            let Some(found) = read_templates().await else {
                return;
            };
            if found == known {
                return;
            }
            KNOWN.set(found.clone());
            if let Some(menu) = weak.upgrade()
                && menu.provider_epoch.get() == epoch
            {
                menu.navigation.preserve_submenu_navigation();
                menu.templates.clear();
                menu.show_templates(&found, &target);
                menu.navigation.model_changed();
            }
        });
    }

    fn show_templates(&self, templates: &Templates, target: &Target) {
        let Some(folder) = &templates.folder else {
            return;
        };
        let files = gio::Menu::new();
        for (index, file) in templates.files.iter().enumerate() {
            let Some(name) = file.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let (target, file) = (target.clone(), file.clone());
            let action = self.template_action(&format!("new-{index}"), move || {
                if let Some(state) = target.state.upgrade() {
                    state.begin_new_entry_from(target.depth, target.folder.clone(), file.clone());
                }
            });
            files.append(Some(&name.replace('_', "__")), Some(&action));
        }
        let submenu = gio::Menu::new();
        submenu.append_section(None, &files);
        submenu.append_section(None, &self.open_folder_section(folder, target));
        let item =
            gio::MenuItem::new_submenu(Some(&crate::i18n::tr("New from Template")), &submenu);
        item.set_icon(&gio::ThemedIcon::new(icons::FILE_PLUS));
        self.templates.holder.append_item(&item);
        refresh_presentation(&self.popover, &self.navigation);
    }

    fn open_folder_section(&self, folder: &Path, target: &Target) -> gio::Menu {
        let (state, folder) = (target.state.clone(), Location::local(folder));
        let action = self.template_action("open-folder", move || {
            if let Some(state) = state.upgrade() {
                state.browser.navigate(folder.clone());
            }
        });
        let section = gio::Menu::new();
        section.append(
            Some(&crate::i18n::tr("Open Templates Folder")),
            Some(&action),
        );
        section
    }

    /// Registers `run` for after the menu has closed and returns its full action name.
    fn template_action(&self, name: &str, run: impl Fn() + 'static) -> String {
        let action = gio::SimpleAction::new(name, None);
        let (dispatch, run) = (self.dispatch.clone(), Rc::new(run));
        action.connect_activate(move |_, _| {
            let run = run.clone();
            dispatch.defer(move || run());
        });
        self.templates.actions.add_action(&action);
        format!("{GROUP}.{name}")
    }
}

async fn read_templates() -> Option<Templates> {
    let folder = templates::folder()?;
    gio::spawn_blocking(move || templates::read(&folder))
        .await
        .ok()
}
