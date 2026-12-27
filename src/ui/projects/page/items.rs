// SPDX-License-Identifier: MIT

//! The folders, files, apps and links in a project.

use std::{
    cell::RefCell,
    path::PathBuf,
    rc::{Rc, Weak},
};

use gtk::{glib, prelude::*};

use super::{Page, hint, on_click, remove_button, row, row_button, row_label, text_button};
use crate::{
    assets::icons,
    i18n::tr,
    model::Location,
    services::projects::{Item, ItemKind, Project},
    ui::{
        controls::form_check_button,
        file_providers,
        page_parts::{clear, link},
        paged::{PagedList, ROWS},
        projects::{app_picker, dialogs, look_up, panel::Panel, start},
        settings::{WrapRow, abbreviate_home},
        tabs_session,
        thumbnail::{ThumbnailSlot, show_customized_icon, show_fallback_icon},
    },
};

const ICON_SIZE: i32 = 22;
/// How many the Home tab lists.
const GLANCE: usize = 5;

pub(super) struct Section {
    list: Rc<PagedList>,
    glance: gtk::Box,
    /// Folder icons that carry a Git badge, and the line that spells it out.
    git: RefCell<Vec<(ThumbnailSlot, gtk::Label)>>,
}

impl Section {
    /// The whole list goes in `files`, and a short one in `home`.
    pub(super) fn new(files: &gtk::Box, home: &WrapRow, page: &Weak<Page>) -> Self {
        let panel = Panel::new("In this project");
        let list = PagedList::new(ROWS, 4);
        list.append_to(&panel.body);
        files.append(&panel.frame);
        let glance = Panel::new("In this project");
        let all = link("Show all");
        on_click(&all, page, |page, _| page.tabs.show_files());
        glance.head.append(&all);
        home.append(&glance.frame);
        Self {
            list,
            glance: glance.body,
            git: RefCell::default(),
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

pub(super) fn add_locations(page: &Weak<Page>, locations: Vec<Location>, folders: bool) {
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
    let Section { list, glance, git } = &page.items;
    clear(glance);
    git.borrow_mut().clear();
    if project.items.is_empty() {
        let text = tr(
            "Nothing here yet. Add what belongs to this project; your files stay where they are.",
        );
        list.say(&text);
        glance.append(&hint(&text));
        return;
    }
    let rows: Vec<gtk::Widget> = project
        .items
        .iter()
        .map(|item| item_row(page, item).upcast())
        .collect();
    list.show(&rows);
    for item in project.items.iter().take(GLANCE) {
        glance.append(&glance_row(page, item));
    }
}

fn open_button(page: &Rc<Page>, item: &Item, icon: &gtk::Widget, detail: &str) -> gtk::Button {
    let button = row_button(icon, &item.label(), detail);
    let opened = item.clone();
    on_click(&button, &Rc::downgrade(page), move |page, _| {
        if let Some(view) = page.view() {
            start::open_item(&view, &opened);
        }
    });
    button
}

fn glance_row(page: &Rc<Page>, item: &Item) -> gtk::Box {
    let row = row();
    row.append(&open_button(page, item, &item_icon(item).widget, ""));
    if page.missing.borrow().contains(&item.target) {
        row.append(&row_label(&tr("Missing"), "project-missing"));
    }
    row
}

fn item_row(page: &Rc<Page>, item: &Item) -> gtk::Box {
    let weak = Rc::downgrade(page);
    let row = row();
    let icon = item_icon(item);
    row.append(&open_button(page, item, &icon.widget, &detail(item)));
    if let Some((slot, path)) = icon.folder {
        file_providers::bind(&slot, Some(path.as_path()));
        let status = row_label("", "project-row-detail");
        status.set_visible(false);
        row.append(&status);
        page.items.git.borrow_mut().push((slot, status));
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

struct Icon {
    widget: gtk::Widget,
    /// What a folder on this computer needs to show its Git status.
    folder: Option<(ThumbnailSlot, PathBuf)>,
}

fn plain_icon(widget: impl IsA<gtk::Widget>) -> Icon {
    Icon {
        widget: widget.upcast(),
        folder: None,
    }
}

fn item_icon(item: &Item) -> Icon {
    let (fallback, location) = match item.kind {
        ItemKind::Link => return plain_icon(crate::assets::primary_icon(icons::GLOBE, ICON_SIZE)),
        ItemKind::App => {
            return match gio_unix::DesktopAppInfo::new(&item.target) {
                Some(app) => plain_icon(app_picker::app_icon(&app)),
                None => plain_icon(crate::assets::primary_icon(icons::APP_WINDOW, ICON_SIZE)),
            };
        }
        ItemKind::Folder => (icons::FOLDER, item.location()),
        ItemKind::File => (
            crate::ui::browser::icon_for_name(&item.label()),
            item.location(),
        ),
    };
    let slot = ThumbnailSlot::new(ICON_SIZE);
    let path = location.as_ref().and_then(Location::native_path);
    match path {
        Some(path) => show_customized_icon(&slot, path, fallback, ICON_SIZE),
        None => show_fallback_icon(&slot, fallback, ICON_SIZE),
    }
    let folder = path
        .filter(|_| item.kind == ItemKind::Folder)
        .map(|path| (slot.clone(), path.to_path_buf()));
    Icon {
        widget: slot.upcast(),
        folder,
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
    let weak = Rc::downgrade(page);
    glib::spawn_future_local(async move {
        let missing = look_up::missing(&project).await;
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
        super::worth::show(&page);
    });
}
