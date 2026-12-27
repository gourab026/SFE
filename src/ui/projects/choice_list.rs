// SPDX-License-Identifier: MIT

//! Choosing one of many by typing a part of its name, a page at a time.

use std::{cell::RefCell, rc::Rc};

use gtk::{glib, prelude::*};

use crate::{
    i18n::tr,
    services::fold_for_search,
    ui::{
        accessibility,
        controls::ModalLayout,
        paged::{Pager, ROWS},
    },
};

pub(super) struct Choice {
    pub(super) icon: gtk::Image,
    pub(super) name: String,
    /// What else finds it.
    pub(super) keywords: String,
}

struct Row {
    row: gtk::ListBoxRow,
    haystack: String,
}

pub(super) struct ChoiceList {
    search: gtk::SearchEntry,
    list: gtk::ListBox,
    rows: Vec<Row>,
    /// The rows that match what is typed.
    found: RefCell<Vec<usize>>,
    pager: Rc<Pager>,
    confirm: glib::WeakRef<gtk::Button>,
}

impl ChoiceList {
    /// Fills the dialog. Enter and a double click press its confirm button.
    pub(super) fn new(
        layout: &ModalLayout,
        name: &str,
        prompt: &str,
        choices: &[Choice],
    ) -> Rc<Self> {
        layout.body.set_vexpand(true);
        let search = gtk::SearchEntry::new();
        search.add_css_class("open-with-search");
        search.set_placeholder_text(Some(&tr(prompt)));
        accessibility::set_label(&search, &tr(prompt));
        let list = gtk::ListBox::new();
        list.add_css_class("open-with-list");
        list.set_activate_on_single_click(false);
        accessibility::set_label(&list, &tr(name));
        let rows: Vec<_> = choices.iter().map(Row::new).collect();
        for row in &rows {
            list.append(&row.row);
        }
        let scroll = gtk::ScrolledWindow::builder()
            .child(&list)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .build();
        scroll.add_css_class("open-with-scroll");
        let pager = Pager::new(ROWS, true);
        layout.body.append(&search);
        layout.body.append(&scroll);
        layout.body.append(&pager.widget);
        let choices = Rc::new(Self {
            search,
            list,
            rows,
            found: RefCell::default(),
            pager,
            confirm: layout.confirm.downgrade(),
        });
        choices.follow();
        choices.find("");
        choices
    }

    fn follow(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.search.connect_search_changed(move |search| {
            if let Some(choices) = weak.upgrade() {
                choices.find(&search.text());
            }
        });
        let weak = Rc::downgrade(self);
        self.pager.connect_turned(move || {
            if let Some(choices) = weak.upgrade() {
                choices.show_page();
            }
        });
        let confirm = self.confirm.clone();
        self.search
            .connect_activate(move |_| click_if_allowed(&confirm));
        let confirm = self.confirm.clone();
        self.list
            .connect_row_activated(move |_, _| click_if_allowed(&confirm));
    }

    pub(super) fn focus_search(&self) {
        self.search.grab_focus();
    }

    /// The index of the selected choice.
    pub(super) fn selected(&self) -> Option<usize> {
        let selected = self.list.selected_row()?;
        self.rows.iter().position(|row| row.row == selected)
    }

    fn find(&self, text: &str) {
        let words = fold_for_search(text.trim());
        let found: Vec<_> = (0..self.rows.len())
            .filter(|index| self.rows[*index].haystack.contains(&words))
            .collect();
        self.pager.set_total(found.len());
        self.pager.go_to(0);
        if let Some(confirm) = self.confirm.upgrade() {
            confirm.set_sensitive(!found.is_empty());
        }
        self.found.replace(found);
        self.show_page();
    }

    /// Shows the rows of the page and selects the first of them.
    fn show_page(&self) {
        let found = self.found.borrow();
        let page = &found[self.pager.range()];
        for (index, row) in self.rows.iter().enumerate() {
            row.row.set_visible(page.contains(&index));
        }
        let first = page.first().map(|index| &self.rows[*index].row);
        self.list.select_row(first);
    }
}

fn click_if_allowed(confirm: &glib::WeakRef<gtk::Button>) {
    if let Some(confirm) = confirm.upgrade().filter(gtk::Button::is_sensitive) {
        confirm.emit_clicked();
    }
}

impl Row {
    fn new(choice: &Choice) -> Self {
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        content.append(&choice.icon);
        let label = gtk::Label::new(Some(&choice.name));
        label.add_css_class("open-with-name");
        label.set_xalign(0.0);
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        content.append(&label);
        let row = gtk::ListBoxRow::builder().child(&content).build();
        row.add_css_class("open-with-row");
        accessibility::set_label(&row, &choice.name);
        Self {
            row,
            haystack: fold_for_search(&format!("{} {}", choice.name, choice.keywords)),
        }
    }
}
