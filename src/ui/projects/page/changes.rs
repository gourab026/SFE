// SPDX-License-Identifier: MIT

//! How much was done on each day of the last five weeks, beside what was done on one
//! of them.

use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::{Rc, Weak},
};

use gtk::prelude::*;

use super::{Page, day};
use crate::{
    services::drive_summary::Day,
    ui::{
        days::today,
        page_parts::label,
        projects::{
            activity,
            calendar::Calendar,
            chart::{self, DayWork},
            look_up,
            panel::{Panel, panel_row},
        },
        settings::WrapRow,
    },
};

pub(super) struct Section {
    row: WrapRow,
    calendar: Rc<Calendar>,
    pub(super) day: day::Section,
    shown: RefCell<Option<(Day, Vec<DayWork>)>>,
    /// The day the user picked.
    picked: Cell<Option<Day>>,
}

/// A commit of one of the project's repositories.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Commit {
    pub(super) time: i64,
    pub(super) subject: String,
    pub(super) repository: String,
}

impl Section {
    pub(super) fn new(home: &gtk::Box, page: &Weak<Page>) -> Self {
        let row = panel_row(home);
        row.set_visible(false);
        let activity = Panel::new("Activity");
        let readout = label("", "overview-note");
        activity.head.append(&readout);
        row.append(&activity.frame);
        let calendar = Calendar::new(&activity.body, readout);
        let page = page.clone();
        calendar.connect_picked(move |day| {
            if let Some(page) = page.upgrade() {
                page.changes.picked.set(Some(day));
                show(&page);
            }
        });
        Self {
            day: day::Section::new(&row),
            row,
            calendar,
            shown: RefCell::default(),
            picked: Cell::default(),
        }
    }
}

pub(super) fn show(page: &Rc<Page>) {
    let Some(project) = page.project() else {
        return;
    };
    let section = &page.changes;
    let activity = activity::of(&page.id);
    let has_folders = !look_up::roots(&project).local.is_empty();
    let is_measured = activity.measured != 0 && has_folders;
    section.row.set_visible(is_measured);
    if !is_measured {
        return;
    }
    let commits = commits(page);
    let today = today();
    let times = commits.iter().map(|commit| commit.time);
    let days = chart::work_by_day(&activity.until(today), times, today);
    let picked = day_to_show(&days, section.picked.get(), today);
    let work = work_on(&days, picked, today);
    let now = Some((today, days));
    if *section.shown.borrow() != now
        && let Some((_, days)) = &now
    {
        section.calendar.show(days, today, picked);
        section.shown.replace(now);
    }
    day::show(page, picked, work, &commits);
}

/// The commits of every repository, newest first. A repository checked out twice has
/// each of its commits only once.
fn commits(page: &Page) -> Vec<Commit> {
    let repositories = page.repositories.borrow();
    let mut found = BTreeMap::new();
    for repository in repositories.iter() {
        let name = repository.top.file_name().unwrap_or_default();
        for commit in &repository.commits {
            found.entry(&commit.id).or_insert_with(|| Commit {
                time: commit.time,
                subject: commit.subject.clone(),
                repository: name.to_string_lossy().into_owned(),
            });
        }
    }
    let mut commits: Vec<_> = found.into_values().collect();
    commits.sort_by_key(|commit| std::cmp::Reverse(commit.time));
    commits
}

fn work_on(days: &[DayWork], day: Day, today: Day) -> DayWork {
    let ago = usize::try_from(today - day).ok();
    ago.and_then(|ago| days.iter().nth_back(ago))
        .copied()
        .unwrap_or_default()
}

/// The day the user picked while it is one of `days`, else the last one with work.
fn day_to_show(days: &[DayWork], picked: Option<Day>, today: Day) -> Day {
    let is_shown = |day: &Day| (0..days.len() as Day).contains(&(today - day));
    picked.filter(is_shown).unwrap_or_else(|| {
        let idle = days.iter().rev().position(|day| !day.is_idle());
        today - idle.unwrap_or(0) as Day
    })
}

#[cfg(test)]
mod tests;
