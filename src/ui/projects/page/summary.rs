// SPDX-License-Identifier: MIT

//! What the project holds and where its Git repositories stand.

use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    sync::atomic::Ordering,
    time::{Duration, Instant},
};

use gtk::{gio, glib, prelude::*};

use super::{Page, hint, row_label};
use crate::{
    assets::icons,
    i18n::{self, tr},
    services::{
        git::{self, Tracking},
        projects::{Repository, Summary, TypeUse, summarize},
    },
    ui::{
        browser::format_file_size,
        latest::Latest,
        modified_date::set_date_with_time,
        page_parts::{bar, clear},
        paged::PagedList,
        projects::{
            activity,
            look_up::{self, Roots},
            panel::Panel,
        },
        settings::{WrapRow, abbreviate_home},
    },
};

const TYPES_SHOWN: usize = 5;
/// Each has its latest commit below it, so these are eight lines.
const REPOSITORIES_SHOWN: usize = 4;
const COMMIT_ICON_SIZE: i32 = 14;
/// Measuring reads every folder, so it is repeated only after this long.
const FRESH: Duration = Duration::from_secs(5 * 60);

pub(super) struct Section {
    frame: gtk::Box,
    contents: gtk::Box,
    repositories_frame: gtk::Box,
    repositories: Rc<PagedList>,
    /// What was measured last while the page is open.
    pub(super) found: RefCell<Option<Summary>>,
    measured: RefCell<Option<Measured>>,
    measuring: Cell<bool>,
    measurement: Latest,
    git: Latest,
}

struct Measured {
    roots: Vec<PathBuf>,
    at: Instant,
}

impl Section {
    pub(super) fn new(row: &WrapRow) -> Self {
        let fills = Panel::new("What fills it");
        let repositories = Panel::new("Git repositories");
        for panel in [&fills, &repositories] {
            panel.frame.set_visible(false);
            row.append(&panel.frame);
        }
        let list = PagedList::new(REPOSITORIES_SHOWN, 6);
        list.append_to(&repositories.body);
        Self {
            frame: fills.frame,
            contents: fills.body,
            repositories_frame: repositories.frame,
            repositories: list,
            found: RefCell::default(),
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
    let Roots {
        local,
        skipped_network,
    } = look_up::roots(&project);
    page.summary
        .frame
        .set_visible(!local.is_empty() || skipped_network);
    read_repositories(page, local.clone());
    if !page.summary.is_fresh(&local) {
        measure(page, local, skipped_network);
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
        let (watched, measured) = (cancel.clone(), roots.clone());
        let found = gio::spawn_blocking(move || summarize(&measured, &cancel)).await;
        let Some(page) = weak.upgrade() else {
            return;
        };
        if watched.load(Ordering::Relaxed) {
            return;
        }
        page.summary.measuring.set(false);
        if let Ok(Some(found)) = found {
            show_contents(&page.summary.contents, &found, skipped_network);
            page.summary.found.replace(Some(found.clone()));
            if !roots.is_empty() {
                activity::note(&page.id, roots, found);
            }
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
    contents.append(&type_table(found));
    if skipped_network {
        contents.append(&hint(&tr("Folders on the network are not measured")));
    }
}

/// One line for each type: its name, its share, how many files and their size.
fn type_table(found: &Summary) -> gtk::Grid {
    let table = gtk::Grid::builder()
        .column_spacing(12)
        .row_spacing(8)
        .build();
    table.add_css_class("project-types");
    for (row, (name, used)) in (0..).zip(shown_types(&found.types)) {
        let size = format_file_size(used.bytes);
        let share = used.bytes as f64 / found.bytes.max(1) as f64;
        let bar = bar(
            share,
            &i18n::list([name.clone(), size.clone()]),
            "overview-fill",
        );
        let name = row_label(&name, "project-row-name");
        name.set_max_width_chars(18);
        table.attach(&name, 0, row, 1, 1);
        table.attach(&bar, 1, row, 1, 1);
        table.attach(&amount(&i18n::count("files", used.files)), 2, row, 1, 1);
        table.attach(&amount(&size), 3, row, 1, 1);
    }
    if found.generated_bytes > 0 {
        let row = shown_types(&found.types).len() as i32;
        let name = row_label(
            &tr("Git history and generated folders"),
            "project-row-detail",
        );
        table.attach(&name, 0, row, 3, 1);
        let size = format_file_size(found.generated_bytes);
        table.attach(&amount(&size), 3, row, 1, 1);
    }
    table
}

fn amount(text: &str) -> gtk::Label {
    let label = gtk::Label::builder().label(text).xalign(1.0).build();
    label.add_css_class("project-row-detail");
    label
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
        let found = gio::spawn_blocking(move || look_up::repositories(&roots, &cancel)).await;
        let Some(page) = weak.upgrade() else {
            return;
        };
        if watched.load(Ordering::Relaxed) {
            return;
        }
        let found = found.unwrap_or_default();
        page.summary
            .repositories_frame
            .set_visible(!found.is_empty());
        let commits = commits_each(found.len());
        let rows: Vec<_> = found
            .iter()
            .map(|repository| repository_row(repository, commits).upcast())
            .collect();
        page.summary.repositories.show(&rows);
        page.repositories.replace(found);
        page.offer_git();
        page.show_findings();
    });
}

/// Fewer repositories leave room for more of what was last done in each.
fn commits_each(repositories: usize) -> usize {
    match repositories {
        1 => 7,
        2 => 3,
        _ => 1,
    }
}

fn repository_row(repository: &Repository, commits: usize) -> gtk::Box {
    let Repository { top, status, .. } = repository;
    let row = gtk::Box::new(gtk::Orientation::Vertical, 2);
    row.append(&line(
        &branch_name(status),
        &abbreviate_home(top),
        &repository_state(status),
    ));
    for commit in repository.commits.iter().take(commits) {
        row.append(&commit_line(commit));
    }
    row
}

fn commit_line(commit: &git::Commit) -> gtk::Box {
    let icon = crate::assets::primary_icon(icons::GIT_COMMIT, COMMIT_ICON_SIZE);
    let subject = row_label(&commit.subject, "project-row-detail");
    subject.set_hexpand(true);
    let date = amount("");
    set_date_with_time(&date, Some(commit.time));
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    line.add_css_class("project-commit-line");
    line.append(&icon);
    line.append(&subject);
    line.append(&date);
    line
}

pub(super) fn branch_name(status: &git::Status) -> String {
    status.branch.as_ref().map_or_else(
        || tr("Not on a branch"),
        |branch| rust_i18n::t!("Branch %{branch}", branch = branch).into_owned(),
    )
}

pub(crate) fn repository_state(status: &git::Status) -> String {
    let parts = state_parts(status);
    if parts.is_empty() {
        tr("No changes")
    } else {
        i18n::list(parts)
    }
}

/// What is left to do in a repository, one count each.
pub(super) fn state_parts(status: &git::Status) -> Vec<String> {
    let Tracking { ahead, behind } = status.tracking.unwrap_or_default();
    [
        ("git_conflicts", status.conflicts),
        ("changes", status.changes),
        ("commits_to_push", ahead),
        ("commits_to_pull", behind),
    ]
    .into_iter()
    .filter(|(_, count)| *count > 0)
    .map(|(kind, count)| i18n::count(kind, count))
    .collect()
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
