// SPDX-License-Identifier: MIT

//! The files last changed in the project's folders.

use std::{
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use gtk::{gio, glib, prelude::*};

use super::{Page, hint, left_off, on_click, row, row_button};
use crate::{
    i18n::tr,
    model::Location,
    services::projects::{RecentFile, recent_files},
    ui::{
        modified_date::set_date_with_time,
        page_parts::clear,
        projects::look_up::{self, unix_seconds},
        settings::abbreviate_home,
        thumbnail::{ThumbnailSlot, show_customized_icon},
    },
};

const SHOWN: usize = 5;
const ICON_SIZE: i32 = 18;

pub(super) fn refresh(page: &Rc<Page>) {
    let Some(project) = page.project() else {
        return;
    };
    let roots = look_up::roots(&project).local;
    let cancel = Arc::new(AtomicBool::new(false));
    page.scan
        .replace(cancel.clone())
        .store(true, Ordering::Relaxed);
    let weak = Rc::downgrade(page);
    let watched = cancel.clone();
    glib::spawn_future_local(async move {
        let Ok(found) = gio::spawn_blocking(move || recent_files(&roots, SHOWN, &cancel)).await
        else {
            return;
        };
        if let Some(page) = weak.upgrade()
            && !watched.load(Ordering::Relaxed)
        {
            show(&page, &found);
        }
    });
}

fn show(page: &Rc<Page>, files: &[RecentFile]) {
    clear(&page.recent);
    if files.is_empty() {
        page.recent
            .append(&hint(&tr("Files you change in this project show up here")));
    }
    for file in files {
        page.recent.append(&file_row(page, file));
    }
    left_off::show_files(page, files);
}

pub(super) fn file_row(page: &Rc<Page>, file: &RecentFile) -> gtk::Box {
    let row = row();
    let name = file.path.file_name().unwrap_or_default().to_string_lossy();
    let icon = ThumbnailSlot::new(ICON_SIZE);
    let fallback = crate::ui::browser::icon_for_name(&name);
    show_customized_icon(&icon, &file.path, fallback, ICON_SIZE);
    let folder = file.path.parent().map(abbreviate_home).unwrap_or_default();
    let main = row_button(&icon, &name, &folder);
    let location = Location::local(&file.path);
    on_click(&main, &Rc::downgrade(page), move |page, _| {
        if let Some(view) = page.view() {
            view.browser().open_location(location.clone());
        }
    });
    let date = gtk::Label::new(None);
    date.add_css_class("project-row-detail");
    set_date_with_time(&date, unix_seconds(file.modified));
    row.append(&main);
    row.append(&date);
    row
}
