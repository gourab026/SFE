// SPDX-License-Identifier: MIT

//! The folders, files, apps and links in a project.

use std::{
    cell::RefCell,
    collections::HashSet,
    rc::{Rc, Weak},
};

use gtk::{gio, glib, prelude::*};

use super::{Page, clear, hint, on_click, remove_button, row, row_button, section, text_button};
use crate::{
    adapters::probes::{self, Presence},
    assets::icons,
    i18n::tr,
    model::Location,
    services::projects::{Item, ItemKind, Project},
    ui::{
        controls::form_check_button,
        file_providers,
        projects::{app_picker, dialogs, start},
        settings::{WrapRow, abbreviate_home},
        tabs_session,
        thumbnail::{ThumbnailSlot, show_customized_icon, show_fallback_icon},
    },
};

const ICON_SIZE: i32 = 22;

pub(super) struct Section {
    list: gtk::Box,
    /// Folder icons that carry a Git badge, and the line that spells it out.
    git: RefCell<Vec<(ThumbnailSlot, gtk::Label)>>,
    pub(super) git_hint: gtk::Label,
}

impl Section {
    pub(super) fn new(body: &gtk::Box, page: &Weak<Page>) -> Self {
        let content = section(body, "In this project");
        let list = gtk::Box::new(gtk::Orientation::Vertical, 4);
        let git_hint = hint(&tr(
            "Turn on Git in Settings → Integrations to see branches and changes here",
        ));
        git_hint.set_visible(false);
        content.append(&list);
        content.append(&git_hint);
        content.append(&add_buttons(page));
        Self {
            list,
            git: RefCell::default(),
            git_hint,
        }
    }

    /// Copies what the Git add-on last reported beside each folder.
    pub(super) fn show_git_status(&self) {
        for (icon, label) in self.git.borrow().iter() {
            let status = icon.decoration_description();
            let status = status.as_deref().and_then(git_status).unwrap_or_default();
            label.set_text(status);
            label.set_visible(!status.is_empty());
        }
    }
}

/// The Git add-on's part of a badge description such as `git: On branch main`.
pub(in crate::ui::projects) fn git_status(description: &str) -> Option<&str> {
    description
        .split("; ")
        .find_map(|part| part.strip_prefix("git: "))
}

fn add_buttons(page: &Weak<Page>) -> WrapRow {
    let buttons = WrapRow::new(8);
    let folder = text_button("Add folder…");
    on_click(&folder, page, |page, button| {
        let page = Rc::downgrade(page);
        dialogs::choose_folder(button, "Add folder", move |location| {
            add_locations(&page, vec![location], true);
        });
    });
    let files = text_button("Add files…");
    on_click(&files, page, |page, button| {
        let page = Rc::downgrade(page);
        dialogs::choose_files(button, "Add files", move |locations| {
            add_locations(&page, locations, false);
        });
    });
    let app = text_button("Add app…");
    on_click(&app, page, |page, button| {
        app_picker::show(button, &page.id)
    });
    let link = text_button("Add link…");
    on_click(&link, page, |page, button| {
        dialogs::add_link(button, &page.id)
    });
    for button in [&folder, &files, &app, &link] {
        buttons.append(button);
    }
    buttons
}

fn add_locations(page: &Weak<Page>, locations: Vec<Location>, folders: bool) {
    let Some(page) = page.upgrade() else {
        return;
    };
    let items: Vec<_> = locations
        .iter()
        .filter_map(|location| Item::for_location(location, folders))
        .collect();
    page.edit(move |project| {
        for item in items {
            project.add(item);
        }
    });
}

pub(super) fn show(page: &Rc<Page>, project: &Project) {
    clear(&page.items.list);
    page.items.git.borrow_mut().clear();
    if project.items.is_empty() {
        page.items.list.append(&hint(&tr(
            "Nothing here yet. Add what belongs to this project; your files stay where they are.",
        )));
    }
    for item in &project.items {
        page.items.list.append(&item_row(page, item));
    }
}

fn item_row(page: &Rc<Page>, item: &Item) -> gtk::Box {
    let weak = Rc::downgrade(page);
    let row = row();
    let main = row_button(&item_icon(page, item), &item.label(), &detail(item));
    let opened = item.clone();
    on_click(&main, &weak, move |page, _| {
        if let Some(view) = page.view() {
            start::open_item(&view, &opened);
        }
    });
    row.append(&main);
    if item.kind == ItemKind::Folder {
        attach_git_label(page, &row, &main);
    }
    if page.missing.borrow().contains(&item.target) {
        append_missing(&weak, &row, item);
    }
    if item.kind != ItemKind::Folder {
        row.append(&open_check(&weak, item));
    }
    let remove = remove_button("Remove from project");
    let gone = item.clone();
    on_click(&remove, &weak, move |page, _| {
        let gone = gone.clone();
        page.edit(move |project| project.items.retain(|item| !is_same(item, &gone)));
    });
    row.append(&remove);
    row
}

fn is_same(item: &Item, other: &Item) -> bool {
    item.kind == other.kind && item.target == other.target
}

fn detail(item: &Item) -> String {
    match item.kind {
        ItemKind::App => String::new(),
        ItemKind::Link => item.target.clone(),
        ItemKind::Folder | ItemKind::File => item.location().map_or_else(String::new, |location| {
            location
                .native_path()
                .map_or_else(|| location.display_path(), abbreviate_home)
        }),
    }
}

fn item_icon(page: &Rc<Page>, item: &Item) -> gtk::Widget {
    let (fallback, location) = match item.kind {
        ItemKind::Link => return crate::assets::primary_icon(icons::GLOBE, ICON_SIZE).upcast(),
        ItemKind::App => {
            return match gio_unix::DesktopAppInfo::new(&item.target) {
                Some(app) => app_picker::app_icon(&app).upcast(),
                None => crate::assets::primary_icon(icons::APP_WINDOW, ICON_SIZE).upcast(),
            };
        }
        ItemKind::Folder => (icons::FOLDER, item.location()),
        ItemKind::File => (
            crate::ui::browser::icon_for_name(&item.label()),
            item.location(),
        ),
    };
    let icon = ThumbnailSlot::new(ICON_SIZE);
    match location.as_ref().and_then(Location::native_path) {
        Some(path) => {
            show_customized_icon(&icon, path, fallback, ICON_SIZE);
            if item.kind == ItemKind::Folder {
                file_providers::bind(&icon, Some(path));
                let status = gtk::Label::new(None);
                status.add_css_class("project-row-detail");
                status.set_visible(false);
                page.items.git.borrow_mut().push((icon.clone(), status));
            }
        }
        None => show_fallback_icon(&icon, fallback, ICON_SIZE),
    }
    icon.upcast()
}

/// Puts the status line made with a folder's icon beside its name.
fn attach_git_label(page: &Rc<Page>, row: &gtk::Box, main: &gtk::Button) {
    let git = page.items.git.borrow();
    if let Some((icon, label)) = git.last()
        && icon.is_ancestor(main)
    {
        row.append(label);
    }
}

fn append_missing(page: &Weak<Page>, row: &gtk::Box, item: &Item) {
    let label = gtk::Label::new(Some(&tr("Missing")));
    label.add_css_class("project-missing");
    row.append(&label);
    if item.kind == ItemKind::App {
        return;
    }
    let locate = text_button("Locate…");
    let lost = item.clone();
    on_click(&locate, page, move |page, button| {
        let Some(old) = lost.location() else {
            return;
        };
        let page = Rc::downgrade(page);
        if lost.kind == ItemKind::Folder {
            dialogs::choose_folder(button, "Locate the folder", move |new| {
                relocate(&page, old, new);
            });
        } else {
            dialogs::choose_files(button, "Locate the file", move |files| {
                if let Some(new) = files.into_iter().next() {
                    relocate(&page, old, new);
                }
            });
        }
    });
    row.append(&locate);
}

/// Points the project at `new`, with everything it keeps under `old`.
fn relocate(page: &Weak<Page>, old: Location, new: Location) {
    let Some(page) = page.upgrade() else {
        return;
    };
    page.edit(move |project| {
        project.relocate(&old, &new);
        if let Some(tabs) = project.tabs.take() {
            project.tabs = tabs_session::relocate(&tabs, &old, &new).or(Some(tabs));
        }
    });
}

fn open_check(page: &Weak<Page>, item: &Item) -> gtk::CheckButton {
    let check = form_check_button(&tr("Opens with the project"));
    check.set_valign(gtk::Align::Center);
    check.set_active(item.open);
    let (page, ticked) = (page.clone(), item.clone());
    check.connect_toggled(move |check| {
        let Some(page) = page.upgrade() else {
            return;
        };
        let (open, ticked) = (check.is_active(), ticked.clone());
        page.edit_in_place(move |project| {
            for item in &mut project.items {
                if is_same(item, &ticked) {
                    item.open = open;
                }
            }
        });
    });
    check
}

/// Looks for every item off the interface thread and marks the missing ones.
pub(super) fn check(page: &Rc<Page>) {
    let Some(project) = page.project() else {
        return;
    };
    let mut missing: HashSet<String> = project
        .items
        .iter()
        .filter(|item| item.kind == ItemKind::App)
        .filter(|item| gio_unix::DesktopAppInfo::new(&item.target).is_none())
        .map(|item| item.target.clone())
        .collect();
    let (targets, locations): (Vec<_>, Vec<_>) = project
        .items
        .iter()
        .filter_map(|item| Some((item.target.clone(), item.location()?)))
        .unzip();
    let weak = Rc::downgrade(page);
    glib::spawn_future_local(async move {
        let found = probes::presence(&locations, &gio::Cancellable::new()).await;
        let absent = targets
            .into_iter()
            .zip(found)
            .filter(|(_, presence)| matches!(presence, Presence::Absent))
            .map(|(target, _)| target);
        missing.extend(absent);
        let Some(page) = weak.upgrade() else {
            return;
        };
        if *page.missing.borrow() == missing {
            return;
        }
        page.missing.replace(missing);
        if let Some(project) = page.project() {
            show(&page, &project);
        }
    });
}
