// SPDX-License-Identifier: MIT

//! The dialog that makes a project or changes its name, colour and icon.

use std::rc::Rc;

use gtk::{gio, glib, prelude::*};

use super::{
    dialogs::{Close, FolderField, error_label, labelled_entry, present, show_error},
    look::LookChooser,
};
use crate::{
    assets::icons,
    i18n::tr,
    model::Location,
    services::{
        PasteItem, ShownName, TransferConflict,
        projects::{Item, Project, clean_name},
    },
    ui::{
        browser::{BrowserView, WeakBrowserView},
        controls::{form_label, modal_layout, segmented_control},
    },
};

const NAME_HELP: &str = "Enter a name of up to 64 characters";

/// What a new project starts with.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Start {
    Empty,
    Tabs,
    Template,
}

const STARTS: [(Start, &str); 3] = [
    (Start::Empty, "Empty"),
    (Start::Tabs, "Open tabs"),
    (Start::Template, "Template folder"),
];

struct NewProject {
    view: WeakBrowserView,
    items: Vec<Item>,
    name: gtk::Entry,
    look: LookChooser,
    starts: Vec<gtk::ToggleButton>,
    template: FolderField,
    parent: FolderField,
    error: gtk::Label,
    confirm: glib::WeakRef<gtk::Button>,
}

/// Asks for a new project's name and look. `items` join it at once; without
/// any, the dialog offers what to start with and the project opens afterwards.
pub(crate) fn show_new(view: &BrowserView, start: Start, items: Vec<Item>) {
    let layout = modal_layout(
        icons::FOLDER_PLUS,
        &tr("New project"),
        &tr("Keep folders, files, apps and links together. Nothing is moved."),
        &tr("Create project"),
    );
    layout.content.add_css_class("wide");
    let name = labelled_entry(&layout.body, "Name", "");
    let look = append_look(&layout.body, &Project::default());
    let choosing = gtk::Box::new(gtk::Orientation::Vertical, 8);
    choosing.set_visible(items.is_empty());
    choosing.append(&form_label(&tr("Start with")));
    let chosen = STARTS
        .iter()
        .position(|(choice, _)| *choice == start)
        .unwrap_or_default();
    let (control, starts) = segmented_control(&STARTS.map(|(_, label)| label), chosen);
    choosing.append(&control);
    let folders = gtk::Box::new(gtk::Orientation::Vertical, 8);
    folders.set_visible(start == Start::Template);
    let template = FolderField::new(&folders, "Template folder to copy");
    let parent = FolderField::new(&folders, "Create the copy in");
    choosing.append(&folders);
    layout.body.append(&choosing);
    if let Some(button) = starts.last() {
        let folders = folders.clone();
        button.connect_toggled(move |button| folders.set_visible(button.is_active()));
    }
    let error = error_label(&layout.body);
    let Some(close) = present(&view.overlay(), &layout) else {
        return;
    };
    name.grab_focus();
    let form = Rc::new(NewProject {
        view: view.downgrade(),
        items,
        name,
        look,
        starts,
        template,
        parent,
        error,
        confirm: layout.confirm.downgrade(),
    });
    layout
        .confirm
        .connect_clicked(move |_| form.clone().confirmed(close.clone()));
}

fn append_look(body: &gtk::Box, project: &Project) -> LookChooser {
    let look = LookChooser::new(project);
    body.append(&form_label(&tr("Color")));
    body.append(&look.colours);
    body.append(&form_label(&tr("Icon")));
    body.append(&look.icons);
    look
}

impl NewProject {
    fn start(&self) -> Start {
        self.starts
            .iter()
            .position(gtk::ToggleButton::is_active)
            .map_or(Start::Empty, |index| STARTS[index].0)
    }

    fn set_ready(&self, ready: bool) {
        if let Some(confirm) = self.confirm.upgrade() {
            confirm.set_sensitive(ready);
        }
    }

    fn confirmed(self: Rc<Self>, close: Close) {
        let Some(name) = clean_name(&self.name.text()) else {
            show_error(&self.error, NAME_HELP);
            return;
        };
        let (colour, icon) = self.look.chosen();
        let mut project = Project::new(name, colour, icon);
        for item in &self.items {
            project.add(item.clone());
        }
        self.set_ready(false);
        glib::spawn_future_local(async move {
            if self.start() == Start::Template
                && let Err(message) = self.copy_template(&mut project).await
            {
                show_error(&self.error, message);
                self.set_ready(true);
                return;
            }
            self.create(project, close).await;
        });
    }

    /// Starts copying the template beside the project's other folders, and adds the copy.
    async fn copy_template(&self, project: &mut Project) -> Result<(), &'static str> {
        let (Some(template), Some(parent)) = (self.template.folder(), self.parent.folder()) else {
            return Err("Choose both folders");
        };
        let target = parent
            .child(std::ffi::OsStr::new(&project.name))
            .filter(|_| !project.name.contains('/'))
            .ok_or("This name cannot be used for a folder")?;
        if target.is_within(&template) {
            return Err("Can\u{2019}t put a folder inside itself");
        }
        if is_taken(&target).await {
            return Err("A folder with this name is already there");
        }
        let browser = self
            .view
            .upgrade()
            .map(|view| view.browser())
            .filter(|browser| browser.can_start_operation() && !browser.has_foreground_operation())
            .ok_or("Wait for the current file operation to finish")?;
        let copy = PasteItem {
            source: template,
            conflict: TransferConflict::FailIfExists,
            target_name: Some(ShownName {
                name: project.name.clone().into(),
                cause: None,
            }),
        };
        browser.transfer(parent, vec![copy], false, false);
        if let Some(folder) = Item::for_location(&target, true) {
            project.add(folder);
        }
        Ok(())
    }

    async fn create(&self, project: Project, close: Close) {
        let (id, name) = (project.id.clone(), project.name.clone());
        let page = project.location();
        let saved = super::change(move |projects| projects.push(project)).await;
        let Some(view) = self.view.upgrade() else {
            return;
        };
        if let Err(error) = saved {
            self.set_ready(true);
            close();
            super::report_failure(&view.overlay(), &error);
            return;
        }
        close();
        if self.start() == Start::Tabs {
            let _ = view
                .widget()
                .activate_action("win.save-project-tabs", Some(&id.to_variant()));
        }
        if self.items.is_empty() {
            if let Some(page) = page {
                view.navigate_location(page);
            }
        } else {
            crate::ui::notice::show_notice(
                &view.overlay(),
                None,
                &rust_i18n::t!("Added to “%{name}”", name = name),
                super::NOTICE_TIME,
            );
        }
    }
}

async fn is_taken(target: &Location) -> bool {
    let Some(path) = target.native_path().map(std::path::Path::to_path_buf) else {
        return false;
    };
    gio::spawn_blocking(move || path.symlink_metadata().is_ok())
        .await
        .unwrap_or(true)
}

pub(super) fn show_edit(anchor: &impl IsA<gtk::Widget>, project: &Project) {
    let layout = modal_layout(
        icons::PENCIL,
        &tr("Edit project"),
        &project.name,
        &tr("Save changes"),
    );
    layout.content.add_css_class("wide");
    let name = labelled_entry(&layout.body, "Name", "");
    name.set_text(&project.name);
    let look = append_look(&layout.body, project);
    let error = error_label(&layout.body);
    let Some(close) = present(anchor, &layout) else {
        return;
    };
    let (anchor, id) = (anchor.as_ref().downgrade(), project.id.clone());
    layout.confirm.connect_clicked(move |_| {
        let Some(name) = clean_name(&name.text()) else {
            show_error(&error, NAME_HELP);
            return;
        };
        let (colour, icon) = look.chosen();
        if let Some(anchor) = anchor.upgrade() {
            super::update(&anchor, &id, move |project| {
                project.name = name;
                project.colour = colour;
                project.icon = icon;
            });
        }
        close();
    });
}
