// SPDX-License-Identifier: MIT

//! The commits and files of the day picked in the activity calendar.

use std::{cell::RefCell, rc::Rc};

use gtk::prelude::*;

use super::{Page, changes::Commit, recent::file_row, row, row_content};
use crate::{
    assets::icons,
    i18n::tr,
    services::{
        drive_summary::Day,
        projects::{FILES_NAMED, RecentFile},
    },
    ui::{
        days::{day_name, local_day, today},
        modified_date::set_date_with_time,
        page_parts::label,
        paged::{PagedList, text_row},
        projects::{chart::DayWork, panel::Panel},
        settings::WrapRow,
    },
};

/// About as many rows as the calendar beside them is tall.
const ROWS_SHOWN: usize = 5;
const ICON_SIZE: i32 = 18;

pub(super) struct Section {
    title: gtk::Label,
    counts: gtk::Label,
    list: Rc<PagedList>,
    shown: RefCell<Option<Shown>>,
}

#[derive(Eq, PartialEq)]
struct Shown {
    day: Day,
    title: String,
    work: DayWork,
    commits: Vec<Commit>,
    /// `None` until the project's folders were read.
    files: Option<Files>,
}

#[derive(Clone, Default, Eq, PartialEq)]
struct Files {
    latest: Vec<RecentFile>,
    /// How many files carry the date of this day, named or not.
    dated: u64,
}

impl Section {
    pub(super) fn new(parent: &WrapRow) -> Self {
        let panel = Panel::new("Today");
        let counts = label("", "overview-note");
        panel.head.append(&counts);
        parent.append(&panel.frame);
        let list = PagedList::with_room(ROWS_SHOWN, 4, blank_row);
        list.append_to(&panel.body);
        Self {
            title: panel.title,
            counts,
            list,
            shown: RefCell::default(),
        }
    }
}

pub(super) fn show(page: &Rc<Page>, day: Day, work: DayWork, commits: &[Commit]) {
    let section = &page.changes.day;
    let on_day = |commit: &&Commit| local_day(commit.time) == Some(day);
    let now = Shown {
        day,
        title: if day == today() {
            tr("Today")
        } else {
            day_name(day)
        },
        work,
        commits: commits.iter().filter(on_day).cloned().collect(),
        files: files_of(page, day),
    };
    let before = section.shown.borrow_mut().take();
    if before.as_ref() != Some(&now) {
        section.title.set_text(&now.title);
        let counts = if work.is_idle() {
            String::new()
        } else {
            work.counts()
        };
        section.counts.set_text(&counts);
        fill(page, &section.list, &now);
        if before.is_some_and(|before| before.day != day) {
            section.list.go_to(0);
        }
    }
    section.shown.replace(Some(now));
}

fn files_of(page: &Page, day: Day) -> Option<Files> {
    let found = page.summary.found.borrow();
    let found = found.as_ref()?;
    Some(Files {
        latest: found.files_by_day.get(&day).cloned().unwrap_or_default(),
        dated: found.days.get(&day).copied().unwrap_or_default(),
    })
}

fn fill(page: &Rc<Page>, list: &PagedList, shown: &Shown) {
    if shown.work.is_idle() {
        list.say(&tr("No changes"));
        return;
    }
    let mut rows: Vec<gtk::Widget> = shown
        .commits
        .iter()
        .map(|commit| commit_row(commit).upcast())
        .collect();
    let named = shown.files.iter().flat_map(|files| &files.latest);
    rows.extend(named.map(|file| file_row(page, file).upcast()));
    if let Some(text) = what_is_left_out(shown) {
        rows.push(text_row(&text));
    }
    list.show(&rows);
}

/// Why fewer files are named than were counted.
fn what_is_left_out(shown: &Shown) -> Option<String> {
    if shown.work.files == 0 {
        return None;
    }
    let Some(files) = &shown.files else {
        return Some(tr("Measuring…"));
    };
    if files.dated > files.latest.len() as u64 {
        let count = crate::i18n::integer(FILES_NAMED as u64);
        let text = rust_i18n::t!("Only the latest %{count} files are listed", count = count);
        return Some(text.into_owned());
    }
    (shown.work.files > files.dated)
        .then(|| tr("Files changed again later, moved or deleted are not listed"))
}

fn commit_row(commit: &Commit) -> gtk::Box {
    let icon = crate::assets::primary_icon(icons::GIT_COMMIT, ICON_SIZE);
    let content = row_content(&icon, &commit.subject, &commit.repository);
    content.add_css_class("project-row-main");
    content.set_hexpand(true);
    let date = gtk::Label::new(None);
    date.add_css_class("project-row-detail");
    set_date_with_time(&date, Some(commit.time));
    let row = row();
    row.append(&content);
    row.append(&date);
    row
}

fn blank_row() -> gtk::Widget {
    let content = row_content(&crate::assets::blank_icon(ICON_SIZE), " ", " ");
    content.add_css_class("project-row-main");
    let row = row();
    row.append(&content);
    row.upcast()
}

#[cfg(test)]
mod tests;
