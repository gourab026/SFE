// SPDX-License-Identifier: MIT

//! Calendar days as the pages with a history write them.

use gtk::glib;

use crate::{
    i18n::tr,
    services::drive_summary::{Day, date_of, day_of},
};

pub(super) fn today() -> Day {
    glib::DateTime::now_local().map_or(0, |now| day_of(&now))
}

/// `12 December`, in the user's language.
pub(super) fn day_name(day: Day) -> String {
    date_of(day).map_or_else(String::new, |date| {
        crate::util::localized_date(&date, &tr("dates.day"))
    })
}

/// The day `at`, in seconds since 1970, falls on here.
pub(super) fn local_day(at: i64) -> Option<Day> {
    glib::DateTime::from_unix_local(at)
        .ok()
        .map(|at| day_of(&at))
}
