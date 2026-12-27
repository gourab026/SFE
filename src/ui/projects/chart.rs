// SPDX-License-Identifier: MIT

//! How much was done on each day, and the last thirty days in one small line.

use gtk::prelude::*;

use crate::{
    i18n::{self, tr},
    services::drive_summary::Day,
    ui::days::{day_name, local_day},
};

const SMALL_DAYS: usize = 30;
const SMALL_BAR_WIDTH: i32 = 2;
const SMALL_BAR_HEIGHT: i32 = 26;
const WEEK: usize = 7;
/// A day's level is how many of these it reaches. Fixed, so that a day on which
/// thousands of files were copied does not make all the others look idle.
const FILE_STEPS: [u64; 4] = [1, 10, 50, 200];
const COMMIT_STEPS: [u64; 4] = [1, 3, 6, 10];

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct DayWork {
    pub(super) files: u64,
    pub(super) commits: usize,
}

impl DayWork {
    pub(super) fn is_idle(self) -> bool {
        self == Self::default()
    }

    /// From 0, a day without work, to 4.
    pub(super) fn level(self) -> usize {
        let reached = |count, steps: [u64; 4]| steps.iter().filter(|step| count >= **step).count();
        reached(self.files, FILE_STEPS).max(reached(self.commits as u64, COMMIT_STEPS))
    }

    /// `12 files, 3 commits`
    pub(super) fn counts(self) -> String {
        let files = (self.files > 0).then(|| i18n::count_u64("files", self.files));
        let commits = (self.commits > 0).then(|| i18n::count("commits", self.commits));
        let parts: Vec<_> = files.into_iter().chain(commits).collect();
        if parts.is_empty() {
            tr("No changes")
        } else {
            i18n::list(parts)
        }
    }
}

/// Joins the files of each day with the commits made on it; the last day is `today`.
pub(super) fn work_by_day(
    files: &[u64],
    commits: impl IntoIterator<Item = i64>,
    today: Day,
) -> Vec<DayWork> {
    let mut days: Vec<_> = files
        .iter()
        .map(|files| DayWork {
            files: *files,
            commits: 0,
        })
        .collect();
    for time in commits {
        let ago = local_day(time).and_then(|day| usize::try_from(today - day).ok());
        let index = ago.and_then(|ago| days.len().checked_sub(ago + 1));
        if let Some(day) = index.and_then(|index| days.get_mut(index)) {
            day.commits += 1;
        }
    }
    days
}

pub(super) fn describe(day: Day, work: DayWork) -> String {
    rust_i18n::t!(
        "%{label}: %{value}",
        label = day_name(day),
        value = work.counts()
    )
    .into_owned()
}

pub(super) fn busiest(days: &[DayWork], today: Day) -> String {
    let most = days.iter().map(|day| day.files).max().unwrap_or(0);
    let Some(index) = days.iter().position(|day| day.files == most && most > 0) else {
        return String::new();
    };
    rust_i18n::t!(
        "Most on %{date}: %{files}",
        date = day_name(today - (days.len() - 1 - index) as Day),
        files = i18n::count_u64("files", most)
    )
    .into_owned()
}

/// The last of `days` in one small line, with the last week marked.
pub(super) fn small(days: &[u64]) -> gtk::Box {
    let days = &days[days.len().saturating_sub(SMALL_DAYS)..];
    let bars = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    bars.set_homogeneous(true);
    bars.set_height_request(SMALL_BAR_HEIGHT);
    bars.set_valign(gtk::Align::Center);
    bars.set_accessible_role(gtk::AccessibleRole::Presentation);
    for (index, files) in days.iter().enumerate() {
        let is_recent = *files > 0 && index + WEEK >= days.len();
        bars.append(&bar(*files, is_recent));
    }
    bars
}

/// At least a line, so that a day without changes is still a day.
fn bar(files: u64, is_marked: bool) -> gtk::Box {
    let work = DayWork { files, commits: 0 };
    let height = SMALL_BAR_HEIGHT * work.level() as i32 / FILE_STEPS.len() as i32;
    let bar = gtk::Box::new(gtk::Orientation::Vertical, 0);
    bar.set_size_request(SMALL_BAR_WIDTH, height.max(2));
    bar.set_valign(gtk::Align::End);
    bar.set_vexpand(true);
    bar.add_css_class("overview-day-bar");
    if is_marked {
        bar.add_css_class("today");
    }
    bar
}

#[cfg(test)]
mod tests;
