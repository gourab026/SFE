// SPDX-License-Identifier: MIT

//! The list of problems, one row each and a page at a time.

use std::{cell::RefCell, rc::Rc};

use gtk::prelude::*;

use super::{
    super::widgets,
    rows::{Filter, Problem},
};
use crate::{
    i18n::{self, tr},
    ui::{
        accessibility,
        paged::{Pager, ROWS},
    },
};

pub(super) struct Table {
    pub(super) widget: gtk::Box,
    pub(super) list: gtk::ListBox,
    problems: Rc<Vec<Problem>>,
    /// The problems the filters leave, by their place in `problems`.
    found: RefCell<Vec<usize>>,
    pager: Rc<Pager>,
}

/// Keeps the severity and file columns as wide in every row.
struct Columns {
    severity: gtk::SizeGroup,
    file: gtk::SizeGroup,
}

impl Table {
    pub(super) fn new(problems: Rc<Vec<Problem>>) -> Rc<Self> {
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.add_css_class("security-table");
        // The list takes the height the other card needs; the page around it does not.
        widget.set_vexpand(false);
        let columns = Columns {
            severity: gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal),
            file: gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal),
        };
        let header = columns.row(
            &widgets::text(&tr("Severity"), "security-column"),
            &widgets::text(&tr("Problem"), "security-column"),
            &widgets::text(&tr("File"), "security-column"),
        );
        header.add_css_class("security-table-header");
        widget.append(&header);
        let list = gtk::ListBox::new();
        list.add_css_class("security-table-rows");
        list.set_vexpand(true);
        accessibility::set_label(&list, &tr("Problems"));
        for problem in problems.iter() {
            list.append(&columns.problem_row(problem));
        }
        list.set_placeholder(Some(&widgets::text(
            &tr("No problems match these filters"),
            "security-empty",
        )));
        widget.append(&list);
        let pager = Pager::new(ROWS, false);
        pager.widget.add_css_class("security-table-footer");
        widget.append(&pager.widget);
        let table = Rc::new(Self {
            widget,
            list,
            problems,
            found: RefCell::default(),
            pager,
        });
        let weak = Rc::downgrade(&table);
        table.pager.connect_turned(move || {
            if let Some(table) = weak.upgrade() {
                table.show_page();
            }
        });
        table
    }

    /// Returns how many problems are left. Goes to the page of the selected one, or to
    /// the first when it is not among them.
    pub(super) fn apply(&self, filter: &Filter) -> usize {
        let found: Vec<usize> = (0..self.problems.len())
            .filter(|index| filter.shows(&self.problems[*index]))
            .collect();
        let count = found.len();
        let selected = self.selected_index();
        let place = found.iter().position(|index| Some(*index) == selected);
        self.found.replace(found);
        self.pager.set_total(count);
        self.pager.go_to(place.unwrap_or(0));
        self.show_page();
        count
    }

    /// Shows the rows of the page and selects the first unless one of them is selected.
    fn show_page(&self) {
        let page = self.found.borrow()[self.pager.range()].to_vec();
        for (index, row) in self.rows().enumerate() {
            row.set_visible(page.contains(&index));
        }
        let is_shown = |selected| page.contains(&selected);
        if !self.selected_index().is_some_and(is_shown) {
            let first = page.first().and_then(|index| self.rows().nth(*index));
            self.list.select_row(first.as_ref());
        }
    }

    fn rows(&self) -> impl Iterator<Item = gtk::ListBoxRow> + '_ {
        (0..).map_while(|index| self.list.row_at_index(index))
    }

    fn selected_index(&self) -> Option<usize> {
        usize::try_from(self.list.selected_row()?.index()).ok()
    }

    pub(super) fn selected(&self) -> Option<Problem> {
        self.problems.get(self.selected_index()?).cloned()
    }
}

impl Columns {
    fn row(
        &self,
        severity: &impl IsA<gtk::Widget>,
        problem: &impl IsA<gtk::Widget>,
        file: &impl IsA<gtk::Widget>,
    ) -> gtk::Box {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 14);
        row.add_css_class("security-row");
        self.severity.add_widget(severity);
        self.file.add_widget(file);
        problem.set_hexpand(true);
        row.append(severity);
        row.append(problem);
        row.append(file);
        row
    }

    fn problem_row(&self, problem: &Problem) -> gtk::ListBoxRow {
        let severity = severity_mark(problem);
        let title = gtk::Label::new(Some(problem.title()));
        title.add_css_class("security-row-title");
        title.set_xalign(0.0);
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let places = places(problem);
        let file = gtk::Label::new(Some(&places));
        file.add_css_class("security-row-file");
        file.set_xalign(0.0);
        file.set_ellipsize(gtk::pango::EllipsizeMode::Start);
        file.set_width_chars(18);
        file.set_max_width_chars(18);
        let row = gtk::ListBoxRow::builder()
            .child(&self.row(&severity, &title, &file))
            .build();
        let name = i18n::list([
            widgets::severity_name(problem.severity),
            problem.title().to_owned(),
            places,
        ]);
        accessibility::set_label(&row, &name);
        row
    }
}

pub(super) fn severity_mark(problem: &Problem) -> gtk::Box {
    let mark = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let swatch = gtk::Box::builder().valign(gtk::Align::Center).build();
    swatch.add_css_class("security-swatch");
    swatch.add_css_class(widgets::severity_class(problem.severity));
    mark.append(&swatch);
    let name = widgets::text(
        &widgets::severity_name(problem.severity),
        "security-row-severity",
    );
    name.set_wrap(false);
    mark.append(&name);
    mark
}

fn places(problem: &Problem) -> String {
    match problem.places.as_slice() {
        [place] => {
            let name = place.file.rsplit('/').next().unwrap_or(&place.file);
            match place.line {
                Some(line) => format!("{name}:{line}"),
                None => name.to_owned(),
            }
        }
        places => i18n::count("security_places", places.len()),
    }
}
