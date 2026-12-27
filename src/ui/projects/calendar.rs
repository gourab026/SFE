// SPDX-License-Identifier: MIT

//! Five weeks of a project's work, a square for each day.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gtk::prelude::*;

use super::chart::{self, DayWork};
use crate::{
    i18n::{self, tr},
    services::drive_summary::{Day, date_of},
    ui::{accessibility, page_parts::label},
};

const WEEK: Day = 7;
const WEEKS_BEFORE: Day = 4;
const GAP: i32 = 4;
const LEVELS: usize = 5;
const SAMPLE_SIZE: i32 = 12;

type Picked = Rc<dyn Fn(Day)>;

pub(super) struct Calendar {
    grid: gtk::FlowBox,
    /// Tells the busiest day, or the one under the pointer.
    readout: gtk::Label,
    resting: RefCell<String>,
    first: Cell<Day>,
    /// The grid changes on its own, not by the user's hand.
    filling: Cell<bool>,
    picked: RefCell<Option<Picked>>,
}

/// The Monday the five weeks up to `today` start with.
fn first_day(today: Day) -> Day {
    // The first of January 1970 was a Thursday.
    let weekday = (today + 3).rem_euclid(WEEK);
    today - weekday - WEEKS_BEFORE * WEEK
}

impl Calendar {
    pub(super) fn new(parent: &gtk::Box, readout: gtk::Label) -> Rc<Self> {
        let grid = gtk::FlowBox::builder()
            .homogeneous(true)
            .min_children_per_line(WEEK as u32)
            .max_children_per_line(WEEK as u32)
            .column_spacing(GAP as u32)
            .row_spacing(GAP as u32)
            .selection_mode(gtk::SelectionMode::Single)
            .build();
        grid.add_css_class("project-calendar");
        accessibility::set_label(&grid, &tr("Activity"));
        parent.append(&weekdays());
        parent.append(&grid);
        parent.append(&legend());
        let calendar = Rc::new(Self {
            grid,
            readout,
            resting: RefCell::default(),
            first: Cell::default(),
            filling: Cell::default(),
            picked: RefCell::default(),
        });
        let weak = Rc::downgrade(&calendar);
        calendar.grid.connect_selected_children_changed(move |_| {
            if let Some(calendar) = weak.upgrade() {
                calendar.tell_picked();
            }
        });
        let motion = gtk::EventControllerMotion::new();
        let weak = Rc::downgrade(&calendar);
        motion.connect_leave(move |_| {
            if let Some(calendar) = weak.upgrade() {
                calendar.readout.set_text(&calendar.resting.borrow());
            }
        });
        calendar.grid.add_controller(motion);
        calendar
    }

    /// Calls `run` with the day the user picks.
    pub(super) fn connect_picked(&self, run: impl Fn(Day) + 'static) {
        self.picked.replace(Some(Rc::new(run)));
    }

    fn tell_picked(&self) {
        let selected = self.grid.selected_children();
        let Some(cell) = selected.first().filter(|_| !self.filling.get()) else {
            return;
        };
        let day = self.first.get() + Day::from(cell.index());
        let picked = self.picked.borrow().clone();
        if let Some(picked) = picked {
            picked(day);
        }
    }

    /// Shows `days`, the last of which is `today`, with `picked` selected.
    pub(super) fn show(&self, days: &[DayWork], today: Day, picked: Day) {
        self.filling.set(true);
        let had_focus = self
            .grid
            .state_flags()
            .contains(gtk::StateFlags::FOCUS_WITHIN);
        self.grid.remove_all();
        self.first.set(first_day(today));
        for day in self.first.get()..self.first.get() + (WEEKS_BEFORE + 1) * WEEK {
            let ago = usize::try_from(today - day).ok();
            let work = ago.and_then(|ago| days.iter().nth_back(ago)).copied();
            self.grid.append(&self.cell(day, work, day == today));
        }
        self.pick(picked);
        if had_focus && let Some(cell) = self.grid.selected_children().first() {
            cell.grab_focus();
        }
        self.filling.set(false);
        self.resting.replace(chart::busiest(days, today));
        self.readout.set_text(&self.resting.borrow());
    }

    fn pick(&self, day: Day) {
        let index = i32::try_from(day - self.first.get()).unwrap_or(-1);
        if let Some(cell) = self.grid.child_at_index(index) {
            self.grid.select_child(&cell);
        }
    }

    /// A day to come has no `work` and only holds its place.
    fn cell(&self, day: Day, work: Option<DayWork>, is_today: bool) -> gtk::FlowBoxChild {
        let date = date_of(day).map_or(0, |date| date.day_of_month());
        let number = gtk::Label::new(Some(&i18n::integer(date.unsigned_abs().into())));
        let cell = gtk::FlowBoxChild::builder().child(&number).build();
        let Some(work) = work else {
            cell.set_sensitive(false);
            cell.set_opacity(0.0);
            cell.update_state(&[gtk::accessible::State::Hidden(true)]);
            return cell;
        };
        cell.add_css_class(&format!("level-{}", work.level()));
        if is_today {
            cell.add_css_class("today");
        }
        let described = chart::describe(day, work);
        accessibility::set_label(&cell, &described);
        let motion = gtk::EventControllerMotion::new();
        let readout = self.readout.downgrade();
        motion.connect_enter(move |_, _, _| {
            if let Some(readout) = readout.upgrade() {
                readout.set_text(&described);
            }
        });
        cell.add_controller(motion);
        cell
    }
}

fn weekdays() -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, GAP);
    row.set_homogeneous(true);
    row.set_margin_bottom(2);
    row.set_accessible_role(gtk::AccessibleRole::Presentation);
    for weekday in 1..=WEEK {
        let name = label(
            &tr(&format!("dates.short_weekday.{weekday}")),
            "overview-day",
        );
        name.set_xalign(0.5);
        row.append(&name);
    }
    row
}

fn legend() -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 3);
    row.set_halign(gtk::Align::End);
    row.set_valign(gtk::Align::End);
    row.set_vexpand(true);
    row.set_margin_top(8);
    row.set_accessible_role(gtk::AccessibleRole::Presentation);
    let less = label(&tr("dates.less_work"), "overview-day");
    less.set_margin_end(5);
    row.append(&less);
    for level in 0..LEVELS {
        let sample = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        sample.set_size_request(SAMPLE_SIZE, SAMPLE_SIZE);
        sample.set_valign(gtk::Align::Center);
        sample.add_css_class("project-day-sample");
        sample.add_css_class(&format!("level-{level}"));
        row.append(&sample);
    }
    let more = label(&tr("dates.more_work"), "overview-day");
    more.set_margin_start(5);
    row.append(&more);
    row
}

#[cfg(test)]
mod tests;
