// SPDX-License-Identifier: MIT

//! How many files changed on each of the last thirty days.

use std::cell::RefCell;

use gtk::prelude::*;

use super::{Page, hint};
use crate::{
    i18n::tr,
    services::drive_summary::Day,
    ui::{
        days::today,
        page_parts::{clear, label},
        projects::{
            activity,
            chart::{self, DayWork},
            look_up,
            panel::Panel,
        },
    },
};

pub(super) struct Section {
    frame: gtk::Box,
    readout: gtk::Label,
    chart: gtk::Box,
    shown: RefCell<Option<(Day, Vec<DayWork>)>>,
}

impl Section {
    pub(super) fn new(home: &gtk::Box) -> Self {
        let panel = Panel::new("Files changed each day");
        let readout = label("", "overview-note");
        panel.head.append(&readout);
        panel.frame.set_visible(false);
        home.append(&panel.frame);
        Self {
            frame: panel.frame,
            readout,
            chart: panel.body,
            shown: RefCell::default(),
        }
    }
}

pub(super) fn show(page: &Page) {
    let Some(project) = page.project() else {
        return;
    };
    let section = &page.changes;
    let activity = activity::of(&page.id);
    let has_folders = !look_up::roots(&project).local.is_empty();
    section
        .frame
        .set_visible(activity.measured != 0 && has_folders);
    let repositories = page.repositories.borrow();
    let commits: Vec<_> = repositories
        .iter()
        .flat_map(|repository| repository.commits.iter().copied())
        .collect();
    let today = today();
    let days = chart::work_by_day(&activity.until(today), &commits, today);
    let now = Some((today, days));
    if *section.shown.borrow() == now {
        return;
    }
    clear(&section.chart);
    section.readout.set_text("");
    let Some((_, days)) = &now else {
        return;
    };
    if days.iter().all(|day| *day == DayWork::default()) {
        let text = tr("Files you change in this project show up here");
        section.chart.append(&hint(&text));
    } else {
        chart::show(&section.chart, &section.readout, days, today);
    }
    section.shown.replace(now);
}
