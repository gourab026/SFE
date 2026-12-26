// SPDX-License-Identifier: MIT

//! Bars for the files changed on each day, with a dot for each commit.

use gtk::prelude::*;

use crate::{
    i18n::{self, tr},
    services::drive_summary::Day,
    ui::{
        accessibility,
        days::{day_name, local_day},
        page_parts::label,
    },
};

const BAR_HEIGHT: i32 = 110;
const LEAST_BAR_WIDTH: i32 = 2;
const SMALL_BAR_HEIGHT: i32 = 26;
const DOTS_SHOWN: usize = 3;
const DOT_SIZE: i32 = 4;
const WEEK: usize = 7;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct DayWork {
    pub(super) files: u64,
    pub(super) commits: usize,
}

/// Joins the files of each day with the commits made on it; the last day is `today`.
pub(super) fn work_by_day(files: &[u64], commits: &[i64], today: Day) -> Vec<DayWork> {
    let mut days: Vec<_> = files
        .iter()
        .map(|files| DayWork {
            files: *files,
            commits: 0,
        })
        .collect();
    for time in commits {
        let ago = local_day(*time).and_then(|day| usize::try_from(today - day).ok());
        let index = ago.and_then(|ago| days.len().checked_sub(ago + 1));
        if let Some(day) = index.and_then(|index| days.get_mut(index)) {
            day.commits += 1;
        }
    }
    days
}

fn describe(day: Day, work: DayWork) -> String {
    let mut parts = vec![i18n::count_u64("files", work.files)];
    if work.commits > 0 {
        parts.push(i18n::count("commits", work.commits));
    }
    rust_i18n::t!(
        "%{label}: %{value}",
        label = day_name(day),
        value = i18n::list(parts)
    )
    .into_owned()
}

fn busiest(days: &[DayWork], today: Day) -> String {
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

/// Fills `chart` with a bar for each of `days`. `readout` tells the busiest day, or
/// the one under the pointer.
pub(super) fn show(chart: &gtk::Box, readout: &gtk::Label, days: &[DayWork], today: Day) {
    let most = days.iter().map(|day| day.files).max().unwrap_or(0);
    let resting = busiest(days, today);
    readout.set_text(&resting);
    let scale = label(&i18n::integer(most), "overview-day");
    chart.append(&scale);
    let bars = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    bars.set_homogeneous(true);
    bars.add_css_class("project-chart");
    bars.set_accessible_role(gtk::AccessibleRole::Img);
    let mut spoken = Vec::new();
    for (index, work) in days.iter().enumerate() {
        let day = today - (days.len() - 1 - index) as Day;
        let described = describe(day, *work);
        let column = day_column(*work, most, day == today);
        read_out(&column, readout, &described);
        bars.append(&column);
        if work.files > 0 || work.commits > 0 {
            spoken.push(described);
        }
    }
    let motion = gtk::EventControllerMotion::new();
    let readout = readout.downgrade();
    motion.connect_leave(move |_| {
        if let Some(readout) = readout.upgrade() {
            readout.set_text(&resting);
        }
    });
    bars.add_controller(motion);
    accessibility::set_label(&bars, &i18n::list(spoken));
    chart.append(&bars);
    chart.append(&dates(days.len(), today));
    if days.iter().any(|day| day.commits > 0) {
        chart.append(&commit_key());
    }
}

fn read_out(column: &gtk::Box, readout: &gtk::Label, text: &str) {
    let motion = gtk::EventControllerMotion::new();
    let (readout, text) = (readout.downgrade(), text.to_owned());
    motion.connect_enter(move |_, _, _| {
        if let Some(readout) = readout.upgrade() {
            readout.set_text(&text);
        }
    });
    column.add_controller(motion);
}

fn day_column(work: DayWork, most: u64, is_today: bool) -> gtk::Box {
    let area = gtk::Box::new(gtk::Orientation::Vertical, 0);
    area.set_height_request(BAR_HEIGHT);
    area.append(&bar(work.files, most, BAR_HEIGHT, is_today));
    let dots = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    dots.set_halign(gtk::Align::Center);
    dots.set_height_request(DOT_SIZE);
    for _ in 0..work.commits.min(DOTS_SHOWN) {
        dots.append(&dot());
    }
    let column = gtk::Box::new(gtk::Orientation::Vertical, 6);
    column.append(&area);
    column.append(&dots);
    column
}

fn dot() -> gtk::Box {
    let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    dot.add_css_class("project-commit");
    dot.set_size_request(DOT_SIZE, DOT_SIZE);
    dot.set_valign(gtk::Align::Center);
    dot
}

/// At least a line, so that a day without changes is still a day.
fn bar(files: u64, most: u64, height: i32, is_marked: bool) -> gtk::Box {
    let filled = f64::from(height) * files as f64 / most.max(1) as f64;
    let bar = gtk::Box::new(gtk::Orientation::Vertical, 0);
    bar.set_size_request(LEAST_BAR_WIDTH, (filled.round() as i32).max(2));
    bar.set_valign(gtk::Align::End);
    bar.set_vexpand(true);
    bar.add_css_class("overview-day-bar");
    if is_marked {
        bar.add_css_class("today");
    }
    bar
}

fn dates(days: usize, today: Day) -> gtk::CenterBox {
    let row = gtk::CenterBox::new();
    let first = today - days.saturating_sub(1) as Day;
    let middle = today - (days / 2) as Day;
    row.set_start_widget(Some(&label(&day_name(first), "overview-day")));
    row.set_center_widget(Some(&label(&day_name(middle), "overview-day")));
    row.set_end_widget(Some(&label(&tr("Today"), "overview-day")));
    row
}

fn commit_key() -> gtk::Box {
    let key = gtk::Box::new(gtk::Orientation::Horizontal, 7);
    key.append(&dot());
    key.append(&label(&tr("Each dot is a Git commit"), "overview-day"));
    key
}

/// The same days in one small line, the last week of them marked.
pub(super) fn small(days: &[u64]) -> gtk::Box {
    let most = days.iter().copied().max().unwrap_or(0);
    let bars = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    bars.set_homogeneous(true);
    bars.set_height_request(SMALL_BAR_HEIGHT);
    bars.set_valign(gtk::Align::Center);
    bars.set_accessible_role(gtk::AccessibleRole::Presentation);
    for (index, files) in days.iter().enumerate() {
        let is_recent = *files > 0 && index + WEEK >= days.len();
        bars.append(&bar(*files, most, SMALL_BAR_HEIGHT, is_recent));
    }
    bars
}

#[cfg(test)]
mod tests;
