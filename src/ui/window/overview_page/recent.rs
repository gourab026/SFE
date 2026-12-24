// SPDX-License-Identifier: MIT

//! The files opened last.

use std::{
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use gtk::{gio, glib, prelude::*};

use super::{
    COLUMN_WIDTH, Page,
    parts::{ItemRow, heading, item_row, link, note},
};
use crate::{
    adapters::mount_watch,
    i18n::tr,
    model::Location,
    ui::{
        browser::icon_for_name,
        disk_space::is_network_mount,
        latest::Latest,
        settings::{WrapRow, abbreviate_home},
        thumbnail::{ThumbnailSlot, show_customized_icon},
        window::sidebar_places::should_show_recent_place,
    },
};

const SHOWN: usize = 5;
/// How many are asked for, since some may be gone.
const ASKED: usize = 40;
const ICON_SIZE: i32 = 18;

#[derive(Default)]
pub(super) struct Recent {
    list: gtk::Box,
    lookup: Latest,
}

struct RecentFile {
    path: PathBuf,
    at: i64,
}

impl Page {
    fn offers_recent(&self) -> bool {
        self.sidebar.upgrade().is_some_and(|sidebar| {
            should_show_recent_place(true, sidebar.recent_availability.get())
        })
    }

    /// Without recent files the projects keep their width instead of taking the whole page.
    pub(super) fn fill_second_column(&self, columns: &WrapRow) {
        if self.offers_recent() {
            return;
        }
        let space = gtk::Box::new(gtk::Orientation::Vertical, 0);
        space.set_width_request(COLUMN_WIDTH);
        space.set_hexpand(true);
        columns.append(&space);
    }

    pub(super) fn append_recent(self: &Rc<Self>, columns: &WrapRow) {
        if !self.offers_recent() {
            return;
        }
        let heading = heading("Recent files");
        let all = link("Show all");
        self.on_click(&all, |page| page.open(Location::uri("recent:///")));
        heading.append(&all);
        let list = &self.recent.list;
        list.set_orientation(gtk::Orientation::Vertical);
        let column = gtk::Box::new(gtk::Orientation::Vertical, 6);
        column.set_width_request(COLUMN_WIDTH);
        column.set_hexpand(true);
        column.append(&heading);
        column.append(list);
        columns.append(&column);
        self.look_up_recent();
    }

    fn look_up_recent(self: &Rc<Self>) {
        let cancel = self.recent.lookup.start();
        let asked = recent_files();
        let page = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let stopped = cancel.clone();
            let found = gio::spawn_blocking(move || existing(asked, &cancel)).await;
            let (Some(page), Ok(found)) = (page.upgrade(), found) else {
                return;
            };
            if !stopped.load(Ordering::Relaxed) {
                page.show_recent(&found);
            }
        });
    }

    fn show_recent(self: &Rc<Self>, files: &[RecentFile]) {
        let list = &self.recent.list;
        if files.is_empty() {
            list.append(&note(&tr("Files you open show up here.")));
        }
        for file in files {
            list.append(&self.recent_row(file).button);
        }
    }

    fn recent_row(self: &Rc<Self>, file: &RecentFile) -> ItemRow {
        let name = file.path.file_name().unwrap_or_default().to_string_lossy();
        let icon = ThumbnailSlot::new(ICON_SIZE);
        show_customized_icon(&icon, &file.path, icon_for_name(&name), ICON_SIZE);
        let folder = file.path.parent().map(abbreviate_home).unwrap_or_default();
        let row = item_row(&icon, &name, &folder);
        crate::ui::modified_date::set_preferred_date(&row.trailing, Some(file.at), "");
        let location = Location::local(&file.path);
        self.on_click(&row.button, move |page| {
            if let Some(sidebar) = page.sidebar.upgrade() {
                sidebar.browser.open_location(location.clone());
            }
        });
        row
    }
}

/// Newest first, without files on the network, which may be slow to answer.
fn recent_files() -> Vec<RecentFile> {
    let mut files: Vec<_> = gtk::RecentManager::default()
        .items()
        .into_iter()
        .filter(gtk::RecentInfo::is_local)
        .filter_map(|item| {
            let path = gio::File::for_uri(&item.uri()).path()?;
            let at = item.modified().to_unix();
            (!is_network_mount(&path)).then_some(RecentFile { path, at })
        })
        .collect();
    let shares = mount_watch::latest();
    files.retain(|file: &RecentFile| !shares.is_remote_share(&file.path));
    files.sort_by_key(|file| std::cmp::Reverse(file.at));
    files.truncate(ASKED);
    files
}

fn existing(files: Vec<RecentFile>, cancel: &Arc<AtomicBool>) -> Vec<RecentFile> {
    files
        .into_iter()
        .take_while(|_| !cancel.load(Ordering::Relaxed))
        .filter(|file| file.path.is_file())
        .take(SHOWN)
        .collect()
}
