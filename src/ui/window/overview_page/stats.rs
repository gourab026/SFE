// SPDX-License-Identifier: MIT

//! Three numbers: files changed lately, what a clean-up would free, and the Trash.

use std::{rc::Rc, sync::atomic::Ordering};

use gtk::{gio, glib, prelude::*};

use super::{
    Page, day_name,
    parts::{clear, label, link},
    today,
};
use crate::{
    i18n::{self, tr},
    model::Location,
    services::drive_summary::{CHANGED_DAYS, Day, date_of, trash_size},
    ui::{
        accessibility, drive_summary, latest::Latest, settings::WrapRow,
        window::sidebar_trash::TrashContents,
    },
};

/// The same for every number, so that two of them do not drift apart on a wide page.
const STAT_WIDTH: i32 = 230;
const DAY_BAR_HEIGHT: i32 = 30;
const DAY_BAR_WIDTH: i32 = 10;

pub(super) struct Stats {
    changed: gtk::Box,
    unused: gtk::Box,
    trash: gtk::Box,
    measurement: Latest,
}

impl Stats {
    pub(super) fn new(content: &gtk::Box) -> Self {
        let row = WrapRow::new(0).aligned_to_top();
        row.add_css_class("overview-stats");
        let stat = || {
            let stat = gtk::Box::new(gtk::Orientation::Vertical, 4);
            stat.add_css_class("overview-stat");
            stat.set_width_request(STAT_WIDTH);
            stat.set_visible(false);
            row.append(&stat);
            stat
        };
        let stats = Self {
            changed: stat(),
            unused: stat(),
            trash: stat(),
            measurement: Latest::default(),
        };
        content.append(&row);
        stats
    }
}

/// The number, and what can be done about it.
fn fill(stat: &gtk::Box, title: &str, value: &str, action: Option<&gtk::Button>) {
    clear(stat);
    stat.append(&label(title, "overview-note"));
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    line.append(&label(value, "overview-stat-value"));
    if let Some(action) = action {
        line.append(action);
    }
    stat.append(&line);
    stat.set_visible(true);
}

impl Page {
    pub(super) fn show_changed_files(&self) {
        let stat = &self.stats.changed;
        let drive = drive_summary::drive(&self.home_drive);
        let count = drive.as_ref().and_then(|drive| drive.latest());
        let Some(count) = count.filter(|count| count.changed.len() == CHANGED_DAYS) else {
            stat.set_visible(false);
            return;
        };
        let is_from_today = count.day == today();
        let title = if is_from_today {
            tr("Changed this week")
        } else {
            let date = day_name(count.day);
            rust_i18n::t!("Changed in the 7 days to %{date}", date = date).into_owned()
        };
        let files = i18n::count_u64("files", count.changed.iter().sum());
        fill(stat, &title, &files, None);
        stat.append(&day_bars(&count.changed, count.day, is_from_today));
    }

    pub(super) fn show_unused_files(self: &Rc<Self>) {
        let stat = &self.stats.unused;
        if !self.offers_clean_up() || !drive_summary::is_loaded() {
            stat.set_visible(false);
            return;
        }
        let found = drive_summary::clean_up();
        let review = link(if found.is_some() {
            "Review…"
        } else {
            "Look for some"
        });
        self.on_click(&review, |page| page.review_unused_files());
        match found {
            Some(found) => {
                let size = i18n::file_size(found.bytes);
                fill(stat, &tr("Can be freed"), &size, Some(&review));
            }
            None => fill(stat, &tr("Unused files"), &tr("Not checked"), Some(&review)),
        }
    }

    pub(super) fn measure_trash(self: &Rc<Self>) {
        let is_empty = self
            .sidebar
            .upgrade()
            .is_some_and(|sidebar| sidebar.trash_contents.get() == TrashContents::Empty);
        let cancel = self.stats.measurement.start();
        if is_empty {
            self.show_trash(&tr("Empty"));
            return;
        }
        let page = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let asked = cancel.clone();
            let found = gio::spawn_blocking(move || trash_size(&asked)).await;
            let (Some(page), Ok(Some(found))) = (page.upgrade(), found) else {
                return;
            };
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            let size = i18n::file_size(found.bytes);
            page.show_trash(&if found.is_partial {
                rust_i18n::t!("At least %{size}", size = size).into_owned()
            } else {
                size
            });
        });
    }

    fn show_trash(self: &Rc<Self>, value: &str) {
        let open = link("Open");
        accessibility::set_label(&open, &tr("Open Trash"));
        self.on_click(&open, |page| page.open(Location::uri("trash:///")));
        fill(&self.stats.trash, &tr("Trash"), value, Some(&open));
    }
}

/// One bar a day, the last of them on `last`.
fn day_bars(changed: &[u64], last: Day, is_last_today: bool) -> gtk::Box {
    let bars = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    bars.set_accessible_role(gtk::AccessibleRole::Img);
    bars.add_css_class("overview-days");
    let most = changed.iter().copied().max().unwrap_or(0).max(1);
    let mut names = Vec::new();
    for (index, files) in changed.iter().enumerate() {
        let ago = changed.len() - 1 - index;
        let weekday = date_of(last - ago as Day).map_or(1, |date| date.day_of_week());
        let height = f64::from(DAY_BAR_HEIGHT) * *files as f64 / most as f64;
        let bar = gtk::Box::new(gtk::Orientation::Vertical, 0);
        bar.set_size_request(DAY_BAR_WIDTH, (height.round() as i32).max(2));
        bar.set_valign(gtk::Align::End);
        bar.set_vexpand(true);
        bar.set_halign(gtk::Align::Center);
        bar.add_css_class("overview-day-bar");
        if ago == 0 && is_last_today {
            bar.add_css_class("today");
        }
        let letter = gtk::Label::new(Some(&tr(&format!("dates.weekday_letter.{weekday}"))));
        letter.add_css_class("overview-day");
        let day = gtk::Box::new(gtk::Orientation::Vertical, 3);
        day.append(&bar);
        day.append(&letter);
        bars.append(&day);
        let name = tr(&format!("dates.weekday.{weekday}"));
        names.push(format!("{name}: {}", i18n::count_u64("files", *files)));
    }
    accessibility::set_label(&bars, &i18n::list(names));
    bars
}
