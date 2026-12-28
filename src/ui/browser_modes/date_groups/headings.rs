// SPDX-License-Identifier: MIT

//! The heading above a month's entries.

use gtk::prelude::*;

use super::plan::GroupKey;

pub(super) fn title(key: GroupKey) -> String {
    match key {
        GroupKey::Folders => crate::i18n::tr("Folders"),
        GroupKey::Month { year, month } => {
            rust_i18n::t!("dates.month_year", month = month_name(month), year = year).to_string()
        }
        GroupKey::Undated => crate::i18n::tr("No date"),
    }
}

pub(super) fn month_name(month: u8) -> String {
    crate::i18n::tr(&format!("dates.standalone_month.{month}"))
}

#[derive(Clone)]
pub(super) struct Heading {
    pub(super) row: gtk::Box,
    title: gtk::Label,
    count: gtk::Label,
    select: gtk::Button,
}

impl Heading {
    pub(super) fn new(select_all: impl Fn() + 'static) -> Self {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        row.add_css_class("date-heading");
        let title = gtk::Label::new(None);
        title.add_css_class("date-heading-title");
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let count = gtk::Label::new(None);
        count.add_css_class("date-heading-count");
        count.set_hexpand(true);
        count.set_xalign(0.0);
        count.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let select = gtk::Button::with_label(&crate::i18n::tr("Select all"));
        select.add_css_class("date-heading-select");
        select.set_valign(gtk::Align::Center);
        select.set_focus_on_click(false);
        select.connect_clicked(move |_| select_all());
        // Its text would come before the name that says which month.
        crate::ui::accessibility::clear_labelled_by(&select);
        row.append(&title);
        row.append(&count);
        row.append(&select);
        Self {
            row,
            title,
            count,
            select,
        }
    }

    pub(super) fn show(&self, key: GroupKey, count: usize, selects: bool) {
        let title = title(key);
        self.title.set_label(&title);
        self.count.set_label(&crate::i18n::count("items", count));
        self.select.set_visible(selects);
        // Every month has this button, so its name says which one.
        crate::ui::accessibility::set_label(
            &self.select,
            &rust_i18n::t!("Select all in %{group}", group = title),
        );
    }
}
