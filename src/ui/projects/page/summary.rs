// SPDX-License-Identifier: MIT

//! What the project holds and where its Git repositories stand.

use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use gtk::{gio, glib, prelude::*};

use super::{Page, clear, hint, row_label, section};
use crate::{
    adapters::mount_watch,
    i18n::{self, tr},
    services::{
        git::{self, Tracking},
        projects::{Item, Summary, TypeUse, summarize},
    },
    ui::{browser::format_file_size, disk_space::is_network_mount, settings::abbreviate_home},
};

const TYPES_SHOWN: usize = 5;
/// Measuring reads every folder, so it is repeated only after this long.
const FRESH: Duration = Duration::from_secs(5 * 60);

pub(super) struct Section {
    frame: gtk::Box,
    contents: gtk::Box,
    repositories: gtk::Box,
    measured: RefCell<Option<Measured>>,
    measuring: Cell<bool>,
    measurement: Latest,
    git: Latest,
}

struct Measured {
    roots: Vec<PathBuf>,
    at: Instant,
}

/// Keeps only the newest of a kind of background work going.
#[derive(Default)]
struct Latest(RefCell<Arc<AtomicBool>>);

impl Latest {
    fn start(&self) -> Arc<AtomicBool> {
        let cancel = Arc::new(AtomicBool::new(false));
        self.0
            .replace(cancel.clone())
            .store(true, Ordering::Relaxed);
        cancel
    }

    fn cancel(&self) {
        self.0.borrow().store(true, Ordering::Relaxed);
    }
}

impl Drop for Latest {
    fn drop(&mut self) {
        self.cancel();
    }
}

impl Section {
    pub(super) fn new(body: &gtk::Box) -> Self {
        let frame = gtk::Box::new(gtk::Orientation::Vertical, 0);
        frame.set_visible(false);
        body.append(&frame);
        let content = section(&frame, "Summary");
        let contents = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let repositories = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.append(&contents);
        content.append(&repositories);
        Self {
            frame,
            contents,
            repositories,
            measured: RefCell::default(),
            measuring: Cell::default(),
            measurement: Latest::default(),
            git: Latest::default(),
        }
    }

    /// Stops what still runs once the page is out of sight.
    pub(super) fn pause(&self) {
        self.git.cancel();
        if self.measuring.replace(false) {
            self.measurement.cancel();
            self.measured.take();
        }
    }

    fn is_fresh(&self, roots: &[PathBuf]) -> bool {
        self.measured
            .borrow()
            .as_ref()
            .is_some_and(|measured| measured.roots == roots && measured.at.elapsed() < FRESH)
    }
}

pub(super) fn refresh(page: &Rc<Page>) {
    let Some(project) = page.project() else {
        return;
    };
    let mounts = mount_watch::latest();
    let (remote, local): (Vec<_>, Vec<_>) = project
        .items
        .iter()
        .filter_map(Item::path)
        .partition(|path| is_network_mount(path) || mounts.is_remote_share(path));
    page.summary
        .frame
        .set_visible(!(local.is_empty() && remote.is_empty()));
    read_repositories(page, local.clone());
    if !page.summary.is_fresh(&local) {
        measure(page, local, !remote.is_empty());
    }
}

fn measure(page: &Rc<Page>, roots: Vec<PathBuf>, skipped_network: bool) {
    let section = &page.summary;
    let cancel = section.measurement.start();
    section.measuring.set(true);
    section.measured.replace(Some(Measured {
        roots: roots.clone(),
        at: Instant::now(),
    }));
    clear(&section.contents);
    section.contents.append(&hint(&tr("Measuring…")));
    let weak = Rc::downgrade(page);
    glib::spawn_future_local(async move {
        let watched = cancel.clone();
        let found = gio::spawn_blocking(move || summarize(&roots, &cancel)).await;
        let Some(page) = weak.upgrade() else {
            return;
        };
        if watched.load(Ordering::Relaxed) {
            return;
        }
        page.summary.measuring.set(false);
        if let Ok(Some(found)) = found {
            show_contents(&page.summary.contents, &found, skipped_network);
        }
    });
}

fn show_contents(contents: &gtk::Box, found: &Summary, skipped_network: bool) {
    clear(contents);
    let size = format_file_size(found.bytes);
    let size = if found.partial {
        rust_i18n::t!("At least %{size}", size = size).into_owned()
    } else {
        size
    };
    let held = rust_i18n::t!(
        "%{files}, %{folders}",
        files = i18n::count("files", found.files),
        folders = i18n::count("folders", found.folders)
    );
    let lately = match found.changed_lately {
        0 => String::new(),
        changed => i18n::count("changed_this_week", changed),
    };
    contents.append(&line(&held, &lately, &size));
    for (name, used) in shown_types(&found.types) {
        let files = i18n::count("files", used.files);
        contents.append(&line(&name, &files, &format_file_size(used.bytes)));
    }
    if found.generated_bytes > 0 {
        let size = format_file_size(found.generated_bytes);
        contents.append(&line(&tr("Git history and generated folders"), "", &size));
    }
    if skipped_network {
        contents.append(&hint(&tr("Folders on the network are not measured")));
    }
}

/// The largest types by name, with the rest added up.
pub(in crate::ui::projects) fn shown_types(types: &[TypeUse]) -> Vec<(String, TypeUse)> {
    let shown = if types.len() == TYPES_SHOWN + 1 {
        types.len()
    } else {
        types.len().min(TYPES_SHOWN)
    };
    let (largest, rest) = types.split_at(shown);
    let mut lines: Vec<_> = largest
        .iter()
        .map(|used| {
            let name = match used.extension.as_str() {
                "" => tr("No extension"),
                extension => format!(".{extension}"),
            };
            (name, used.clone())
        })
        .collect();
    if !rest.is_empty() {
        let used = TypeUse {
            extension: String::new(),
            files: rest.iter().map(|used| used.files).sum(),
            bytes: rest.iter().map(|used| used.bytes).sum(),
        };
        lines.push((tr("Other types"), used));
    }
    lines
}

fn read_repositories(page: &Rc<Page>, roots: Vec<PathBuf>) {
    let cancel = page.summary.git.start();
    let weak = Rc::downgrade(page);
    glib::spawn_future_local(async move {
        let watched = cancel.clone();
        let found = gio::spawn_blocking(move || repositories(&roots, &cancel)).await;
        let Some(page) = weak.upgrade() else {
            return;
        };
        if watched.load(Ordering::Relaxed) {
            return;
        }
        let list = &page.summary.repositories;
        clear(list);
        for (top, status) in found.unwrap_or_default() {
            list.append(&repository_line(&top, &status));
        }
    });
}

/// Every repository the project reaches into, once.
fn repositories(roots: &[PathBuf], cancel: &AtomicBool) -> Vec<(PathBuf, git::Status)> {
    let mut tops: Vec<PathBuf> = Vec::new();
    for top in roots.iter().filter_map(|root| git::repository_of(root)) {
        if !tops.contains(&top) {
            tops.push(top);
        }
    }
    tops.into_iter()
        .filter_map(|top| git::status(&top, cancel).map(|status| (top, status)))
        .collect()
}

fn repository_line(top: &Path, status: &git::Status) -> gtk::Box {
    let branch = status.branch.as_ref().map_or_else(
        || tr("Not on a branch"),
        |branch| rust_i18n::t!("Branch %{branch}", branch = branch).into_owned(),
    );
    line(&branch, &abbreviate_home(top), &repository_state(status))
}

pub(in crate::ui::projects) fn repository_state(status: &git::Status) -> String {
    let Tracking { ahead, behind } = status.tracking.unwrap_or_default();
    let parts: Vec<_> = [
        ("git_conflicts", status.conflicts),
        ("changes", status.changes),
        ("commits_to_push", ahead),
        ("commits_to_pull", behind),
    ]
    .into_iter()
    .filter(|(_, count)| *count > 0)
    .map(|(kind, count)| i18n::count(kind, count))
    .collect();
    if parts.is_empty() {
        tr("No changes")
    } else {
        i18n::list(parts)
    }
}

fn line(name: &str, detail: &str, value: &str) -> gtk::Box {
    let labels = gtk::Box::new(gtk::Orientation::Vertical, 0);
    labels.set_hexpand(true);
    labels.append(&row_label(name, "project-row-name"));
    if !detail.is_empty() {
        labels.append(&row_label(detail, "project-row-detail"));
    }
    let value = gtk::Label::new(Some(value));
    value.add_css_class("project-row-detail");
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    line.add_css_class("project-summary-line");
    line.append(&labels);
    line.append(&value);
    line
}
