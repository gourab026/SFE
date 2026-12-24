// SPDX-License-Identifier: MIT

//! The list of years and months beside the photos, which jumps to a month.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gtk::prelude::*;

use super::{headings::month_name, plan::GroupKey};

/// The listing keeps at least this width before the list may take its share.
const ROOM_BESIDE: i32 = 480;

pub(super) struct Months {
    pub(super) scroll: gtk::ScrolledWindow,
    list: gtk::ListBox,
    rows: Rc<RefCell<Vec<(GroupKey, gtk::ListBoxRow)>>>,
    current: Cell<Option<GroupKey>>,
}

impl Months {
    pub(super) fn new(jump: impl Fn(GroupKey) + 'static) -> Self {
        let list = gtk::ListBox::new();
        list.add_css_class("date-months");
        list.set_selection_mode(gtk::SelectionMode::None);
        list.set_activate_on_single_click(true);
        crate::ui::accessibility::set_label(&list, &crate::i18n::tr("Months"));
        let scroll = gtk::ScrolledWindow::builder()
            .child(&list)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .visible(false)
            .build();
        scroll.add_css_class("date-months-scroll");
        let rows: Rc<RefCell<Vec<(GroupKey, gtk::ListBoxRow)>>> = Rc::default();
        let activated = rows.clone();
        list.connect_row_activated(move |_, row| {
            let key = activated
                .borrow()
                .iter()
                .find(|(_, candidate)| candidate == row)
                .map(|(key, _)| *key);
            if let Some(key) = key {
                jump(key);
            }
        });
        Self {
            scroll,
            list,
            rows,
            current: Cell::new(None),
        }
    }

    /// `keys` runs from the newest month. One month needs no list.
    pub(super) fn show(&self, keys: &[GroupKey]) {
        let unchanged = {
            let rows = self.rows.borrow();
            rows.len() == keys.len() && rows.iter().zip(keys).all(|((shown, _), key)| shown == key)
        };
        if unchanged {
            return;
        }
        self.current.set(None);
        self.rows.borrow_mut().clear();
        self.list.remove_all();
        let mut shown_year = None;
        for key in keys {
            let name = match *key {
                GroupKey::Month { year, month } => {
                    if shown_year.replace(year) != Some(year) {
                        self.append_year(year);
                    }
                    month_name(month)
                }
                GroupKey::Folders | GroupKey::Undated => super::headings::title(*key),
            };
            let row = gtk::ListBoxRow::builder()
                .child(&label(&name))
                .selectable(false)
                .build();
            crate::ui::accessibility::set_label(&row, &super::headings::title(*key));
            self.list.append(&row);
            self.rows.borrow_mut().push((*key, row));
        }
    }

    fn append_year(&self, year: i32) {
        let row = gtk::ListBoxRow::builder()
            .child(&label(&year.to_string()))
            .selectable(false)
            .activatable(false)
            .focusable(false)
            .build();
        row.add_css_class("date-year");
        self.list.append(&row);
    }

    /// `width` is what the photos and this list share.
    pub(super) fn fit(&self, width: i32) {
        let own = self.list.measure(gtk::Orientation::Horizontal, -1).1;
        let roomy = width <= 0 || width >= ROOM_BESIDE + own;
        self.scroll
            .set_visible(roomy && self.rows.borrow().len() > 1);
    }

    pub(super) fn mark(&self, key: Option<GroupKey>) {
        if self.current.replace(key) == key {
            return;
        }
        for (candidate, row) in self.rows.borrow().iter() {
            let current = Some(*candidate) == key;
            if current {
                row.add_css_class("current");
                self.reveal(row);
            } else {
                row.remove_css_class("current");
            }
            crate::ui::accessibility::set_selected(row, current);
        }
    }

    fn reveal(&self, row: &gtk::ListBoxRow) {
        let Some(bounds) = row.compute_bounds(&self.list) else {
            return;
        };
        let top = f64::from(bounds.y());
        self.scroll
            .vadjustment()
            .clamp_page(top, top + f64::from(bounds.height()));
    }
}

fn label(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.set_xalign(0.0);
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    label
}
