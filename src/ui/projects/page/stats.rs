// SPDX-License-Identifier: MIT

//! A few numbers about the project. One without anything to count is not shown.

use gtk::prelude::*;

use super::{Page, summary::state_parts};
use crate::{
    i18n::{self, tr},
    services::projects::{Project, Repository},
    ui::{
        page_parts::{bar, clear, label},
        projects::{activity, look_up},
        settings::WrapRow,
    },
};

const STAT_WIDTH: i32 = 190;

pub(super) struct Stats {
    changed: gtk::Box,
    tasks: gtk::Box,
    branch: gtk::Box,
    size: gtk::Box,
}

impl Stats {
    pub(super) fn new(home: &gtk::Box) -> Self {
        let row = WrapRow::new(0).aligned_to_top();
        let stat = || {
            let stat = gtk::Box::new(gtk::Orientation::Vertical, 4);
            stat.add_css_class("overview-stat");
            stat.set_width_request(STAT_WIDTH);
            stat.set_hexpand(true);
            stat.set_visible(false);
            row.append(&stat);
            stat
        };
        let stats = Self {
            changed: stat(),
            tasks: stat(),
            branch: stat(),
            size: stat(),
        };
        home.append(&row);
        stats
    }
}

fn fill(stat: &gtk::Box, title: &str, value: &str, detail: &str) {
    clear(stat);
    stat.append(&label(title, "overview-note"));
    stat.append(&label(value, "overview-stat-value"));
    if !detail.is_empty() {
        stat.append(&label(detail, "overview-note"));
    }
    stat.set_visible(true);
}

pub(super) fn show(page: &Page) {
    let Some(project) = page.project() else {
        return;
    };
    show_tasks(&page.stats.tasks, &project);
    show_branch(&page.stats.branch, &page.repositories.borrow());
    show_files(page, &project);
}

fn show_files(page: &Page, project: &Project) {
    let Stats { changed, size, .. } = &page.stats;
    let activity = activity::of(&page.id);
    if activity.measured == 0 || look_up::roots(project).local.is_empty() {
        changed.set_visible(false);
        size.set_visible(false);
        return;
    }
    let today = activity.days.get(&crate::ui::days::today()).copied();
    let today = rust_i18n::t!(
        "%{label}: %{value}",
        label = tr("Today"),
        value = i18n::count_u64("files", today.unwrap_or_default())
    );
    let files = i18n::count("files", activity.changed_lately);
    fill(changed, &tr("Changed this week"), &files, &today);
    let bytes = i18n::file_size(activity.bytes);
    let bytes = if activity.partial {
        rust_i18n::t!("At least %{size}", size = bytes).into_owned()
    } else {
        bytes
    };
    let found = page.summary.found.borrow();
    let files = found.as_ref().map(|found| found.files);
    let files = files.map_or_else(String::new, |files| i18n::count("files", files));
    fill(size, &tr("Size"), &bytes, &files);
}

pub(super) fn tasks_done(project: &Project) -> String {
    rust_i18n::t!(
        "%{done} of %{total} done",
        done = project.tasks_done(),
        total = project.tasks.len()
    )
    .into_owned()
}

fn show_tasks(stat: &gtk::Box, project: &Project) {
    if project.tasks.is_empty() {
        stat.set_visible(false);
        return;
    }
    let done = tasks_done(project);
    fill(stat, &tr("Checklist"), &done, "");
    let share = project.tasks_done() as f64 / project.tasks.len() as f64;
    stat.append(&bar(share, &done, "overview-used"));
}

/// The first repository with something left to do, or else the first.
fn show_branch(stat: &gtk::Box, repositories: &[Repository]) {
    let unfinished = |repository: &&Repository| !state_parts(&repository.status).is_empty();
    let repository = repositories.iter().find(unfinished);
    let Some(repository) = repository.or(repositories.first()) else {
        stat.set_visible(false);
        return;
    };
    let mut parts = state_parts(&repository.status).into_iter();
    let first = parts.next().unwrap_or_else(|| tr("No changes"));
    let title = super::summary::branch_name(&repository.status);
    fill(stat, &title, &first, &i18n::list(parts));
}
