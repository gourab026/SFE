// SPDX-License-Identifier: MIT

//! Where the work stopped: the files changed last, the newest picture among them, the
//! next task, and the way back in.

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::{Rc, Weak},
};

use gtk::prelude::*;

use super::{Page, hint, on_click, opening, recent, text_button};
use crate::{
    assets::icons,
    i18n::tr,
    model::Location,
    services::{
        is_image_path,
        projects::{Project, RecentFile},
    },
    ui::{
        accessibility,
        page_parts::{clear, label},
        preferences::PreferenceManager,
        projects::panel::Panel,
        settings::WrapRow,
        thumbnail::{ThumbnailSlot, set_thumbnail_or_icon_for_path},
    },
};

const FILES_SHOWN: usize = 3;
const PICTURE_SIZE: i32 = 180;
const PICTURE_ICON_SIZE: i32 = 48;
const WIDTH: i32 = 420;
const FILES_WIDTH: i32 = 260;

pub(super) struct Section {
    picture: Picture,
    files: gtk::Box,
    next: gtk::Label,
    opens: gtk::Label,
}

struct Picture {
    /// Hidden while there is no picture; the button inside while thumbnails are off.
    holder: gtk::Box,
    button: gtk::Button,
    slot: ThumbnailSlot,
    name: gtk::Label,
    path: RefCell<Option<PathBuf>>,
}

impl Section {
    pub(super) fn new(row: &WrapRow, page: &Weak<Page>) -> Self {
        let panel = Panel::new("You left off");
        panel.frame.set_width_request(WIDTH);
        let columns = WrapRow::new(20).aligned_to_top();
        let picture = Picture::new(page);
        columns.append(&picture.holder);
        let files = gtk::Box::new(gtk::Orientation::Vertical, 4);
        let next = label("", "project-next");
        let opens = hint("");
        opens.set_hexpand(true);
        opens.set_valign(gtk::Align::Center);
        let open = text_button("Open project");
        open.add_css_class("primary");
        on_click(&open, page, |page, _| page.window_action("open-project"));
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        line.append(&open);
        line.append(&opens);
        let work = gtk::Box::new(gtk::Orientation::Vertical, 12);
        work.set_width_request(FILES_WIDTH);
        work.set_hexpand(true);
        work.append(&files);
        work.append(&next);
        work.append(&line);
        columns.append(&work);
        panel.body.append(&columns);
        row.append(&panel.frame);
        Self {
            picture,
            files,
            next,
            opens,
        }
    }

    /// The task to go on with, and what the button brings up.
    pub(super) fn show_plan(&self, project: &Project) {
        self.opens.set_text(&opening::summary(project));
        // Always there, so that the first task does not push the page down.
        self.next.set_text(&match project.next_task() {
            Some(task) => {
                rust_i18n::t!("Next on the checklist: %{task}", task = task.text).into_owned()
            }
            None if project.tasks.is_empty() => tr("No tasks yet"),
            None => tr("Everything on the checklist is done"),
        });
    }
}

pub(super) fn show_files(page: &Rc<Page>, files: &[RecentFile]) {
    let section = &page.left_off;
    clear(&section.files);
    if files.is_empty() {
        let text = tr("Files you change in this project show up here");
        section.files.append(&hint(&text));
    }
    for file in files.iter().take(FILES_SHOWN) {
        section.files.append(&recent::file_row(page, file));
    }
    let picture = files.iter().find(|file| is_image_path(&file.path));
    section
        .picture
        .show(picture.map(|picture| picture.path.clone()));
}

impl Picture {
    fn new(page: &Weak<Page>) -> Self {
        let slot = ThumbnailSlot::new(PICTURE_SIZE);
        slot.fill_with_thumbnail();
        // Keeps the icon small while there is no thumbnail.
        slot.set_content_inset((PICTURE_SIZE - PICTURE_ICON_SIZE) / 2);
        let button = gtk::Button::builder()
            .child(&slot)
            .has_frame(false)
            .halign(gtk::Align::Start)
            .build();
        button.add_css_class("project-picture");
        on_click(&button, page, |page, _| {
            let path = page.left_off.picture.path.borrow().clone();
            if let (Some(view), Some(path)) = (page.view(), path) {
                view.browser().open_location(Location::local(path));
            }
        });
        let name = label("", "project-row-detail");
        name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        name.set_max_width_chars(24);
        let shown = gtk::Box::new(gtk::Orientation::Vertical, 6);
        shown.append(&button);
        shown.append(&name);
        PreferenceManager::shared().bind_preference(
            &shown,
            PreferenceManager::show_thumbnails,
            |shown, thumbnails| shown.set_visible(thumbnails),
        );
        let holder = gtk::Box::new(gtk::Orientation::Vertical, 0);
        holder.set_visible(false);
        holder.append(&shown);
        Self {
            holder,
            button,
            slot,
            name,
            path: RefCell::default(),
        }
    }

    fn show(&self, path: Option<PathBuf>) {
        self.holder.set_visible(path.is_some());
        if let Some(path) = path.as_ref().filter(|path| self.is_new(path)) {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            self.name.set_text(&name);
            accessibility::set_label(&self.button, &name);
            set_thumbnail_or_icon_for_path(
                &self.slot,
                path,
                icons::PICTURES,
                PICTURE_ICON_SIZE,
                PICTURE_SIZE,
            );
        }
        self.path.replace(path);
    }

    fn is_new(&self, path: &Path) -> bool {
        self.path.borrow().as_deref() != Some(path)
    }
}
