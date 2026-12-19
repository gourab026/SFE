// SPDX-License-Identifier: MIT

//! The files last changed in the project's folders.

use std::{
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::UNIX_EPOCH,
};

use gtk::{gio, glib, prelude::*};

use super::{Page, clear, hint, on_click, row, row_button};
use crate::{
    i18n::tr,
    model::Location,
    services::projects::{Item, RecentFile, recent_files},
    ui::{
        disk_space::is_network_mount,
        file_providers,
        settings::abbreviate_home,
        thumbnail::{ThumbnailSlot, show_customized_icon},
    },
};

const SHOWN: usize = 8;
const ICON_SIZE: i32 = 18;

struct Scan {
    files: Vec<RecentFile>,
    has_repository: bool,
}

fn scan(roots: &[PathBuf], cancel: &AtomicBool) -> Scan {
    let local: Vec<_> = roots
        .iter()
        .filter(|root| !is_network_mount(root))
        .cloned()
        .collect();
    Scan {
        has_repository: local.iter().any(|root| root.join(".git").exists()),
        files: recent_files(&local, SHOWN, cancel),
    }
}

pub(super) fn refresh(page: &Rc<Page>) {
    let Some(project) = page.project() else {
        return;
    };
    let roots: Vec<_> = project.items.iter().filter_map(Item::path).collect();
    let cancel = Arc::new(AtomicBool::new(false));
    page.scan
        .replace(cancel.clone())
        .store(true, Ordering::Relaxed);
    let weak = Rc::downgrade(page);
    let watched = cancel.clone();
    glib::spawn_future_local(async move {
        let Ok(found) = gio::spawn_blocking(move || scan(&roots, &cancel)).await else {
            return;
        };
        if let Some(page) = weak.upgrade()
            && !watched.load(Ordering::Relaxed)
        {
            page.items
                .git_hint
                .set_visible(found.has_repository && !file_providers::serves_version_control());
            show(&page, &found.files);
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
}

fn file_row(page: &Rc<Page>, file: &RecentFile) -> gtk::Box {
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
    let seconds = file
        .modified
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|age| i64::try_from(age.as_secs()).ok());
    crate::ui::modified_date::set_preferred_date(&date, seconds, "");
    row.append(&main);
    row.append(&date);
    row
}
