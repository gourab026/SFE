// SPDX-License-Identifier: MIT

//! The projects, each with where its work stands.

use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

use gtk::{gio, glib, prelude::*};

use super::{
    COLUMN_WIDTH, Page,
    parts::{ItemRow, button, clear, heading, item_row, link, note, primary},
};
use crate::{
    adapters::mount_watch,
    i18n::tr,
    services::{
        git,
        projects::{Project, recent_files},
    },
    ui::{
        disk_space::is_network_mount,
        latest::Latest,
        projects::{self, Start},
        security_scan::worst_problems,
        settings::WrapRow,
    },
};

const SHOWN: usize = 5;
const ICON_SIZE: i32 = 18;

#[derive(Default)]
pub(super) struct Projects {
    list: gtk::Box,
    links: gtk::Box,
    shows_all: Cell<bool>,
    /// What the last scans found, in the order of the projects.
    problems: RefCell<Vec<Option<String>>>,
    lookup: Latest,
}

/// Where the work on a project stands.
#[derive(Default)]
struct Work {
    git: Option<git::Status>,
    changed: Option<SystemTime>,
}

impl Page {
    pub(super) fn append_projects(self: &Rc<Self>, columns: &WrapRow) {
        let heading = heading("Projects");
        let links = &self.projects.links;
        links.set_spacing(14);
        links.append(&self.new_project(link("New project…"), Start::Empty));
        links.append(&self.new_project(link("Save tabs as project…"), Start::Tabs));
        heading.append(links);
        let list = &self.projects.list;
        list.set_orientation(gtk::Orientation::Vertical);
        let column = gtk::Box::new(gtk::Orientation::Vertical, 6);
        column.set_width_request(COLUMN_WIDTH);
        column.set_hexpand(true);
        column.append(&heading);
        column.append(list);
        columns.append(&column);
        self.show_projects();
    }

    fn new_project(self: &Rc<Self>, button: gtk::Button, start: Start) -> gtk::Button {
        self.on_click(&button, move |page| {
            if let Some(sidebar) = page.sidebar.upgrade() {
                projects::show_new(&sidebar.view, start, Vec::new());
            }
        });
        button
    }

    pub(super) fn show_scan_changes(self: &Rc<Self>) {
        if *self.projects.problems.borrow() != problems(&projects::all()) {
            self.show_projects();
        }
    }

    pub(super) fn show_projects(self: &Rc<Self>) {
        let all = projects::all();
        self.projects.problems.replace(problems(&all));
        let list = &self.projects.list;
        clear(list);
        self.projects.links.set_visible(!all.is_empty());
        if all.is_empty() {
            self.offer_first_project();
            return;
        }
        let shown = if self.projects.shows_all.get() {
            all.len()
        } else {
            all.len().min(SHOWN)
        };
        let rows: Vec<_> = all[..shown]
            .iter()
            .filter_map(|project| self.project_row(project))
            .collect();
        if shown < all.len() {
            let more = link("Show all");
            more.add_css_class("overview-more");
            self.on_click(&more, |page| {
                page.projects.shows_all.set(true);
                page.show_projects();
            });
            list.append(&more);
        }
        self.look_up_work(rows);
    }

    fn offer_first_project(self: &Rc<Self>) {
        let buttons = WrapRow::new(8);
        buttons.append(&self.new_project(primary("New project…"), Start::Empty));
        buttons.append(&self.new_project(button("Save tabs as project…"), Start::Tabs));
        let list = &self.projects.list;
        list.append(&note(&tr(
            "A project keeps its folders, apps and links together, so one click opens everything.",
        )));
        list.append(&buttons);
    }

    /// Also gives back the folders to look into.
    fn project_row(self: &Rc<Self>, project: &Project) -> Option<(ItemRow, Vec<PathBuf>)> {
        let location = project.location()?;
        let icon = crate::assets::blank_icon(ICON_SIZE);
        projects::show_icon(&icon, project);
        let row = item_row(&icon, &project.name, "");
        row.detail.set_visible(false);
        if let Some(problems) = worst_problems(&project.id) {
            row.trailing.set_text(&problems);
            row.trailing.add_css_class("overview-problems");
        }
        self.on_click(&row.button, move |page| page.open(location.clone()));
        self.projects.list.append(&row.button);
        let mounts = mount_watch::latest();
        let folders = project
            .folders()
            .into_iter()
            .filter(|folder| !is_network_mount(folder) && !mounts.is_remote_share(folder))
            .collect();
        Some((row, folders))
    }

    fn look_up_work(&self, rows: Vec<(ItemRow, Vec<PathBuf>)>) {
        let cancel = self.projects.lookup.start();
        glib::spawn_future_local(async move {
            for (row, folders) in rows {
                let asked = cancel.clone();
                let work = gio::spawn_blocking(move || work_in(&folders, &asked)).await;
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                show_work(&row, &work.unwrap_or_default());
            }
        });
    }
}

fn problems(projects: &[Project]) -> Vec<Option<String>> {
    projects
        .iter()
        .map(|project| worst_problems(&project.id))
        .collect()
}

fn work_in(folders: &[PathBuf], cancel: &AtomicBool) -> Work {
    let repository = folders.iter().find_map(|folder| git::repository_of(folder));
    Work {
        git: repository.and_then(|top| git::status(&top, cancel)),
        changed: recent_files(folders, 1, cancel)
            .first()
            .map(|file| file.modified),
    }
}

fn show_work(row: &ItemRow, work: &Work) {
    if let Some(status) = &work.git {
        row.detail.set_text(&projects::repository_state(status));
        row.detail.set_visible(true);
    }
    if !row.trailing.text().is_empty() {
        return;
    }
    let seconds = work
        .changed
        .and_then(|changed| changed.duration_since(UNIX_EPOCH).ok())
        .and_then(|age| i64::try_from(age.as_secs()).ok());
    crate::ui::modified_date::set_preferred_date(&row.trailing, seconds, "");
}
