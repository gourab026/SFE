// SPDX-License-Identifier: MIT

//! The list of problems, one row each.

use std::{cell::RefCell, rc::Rc};

use gtk::prelude::*;

use super::{
    super::widgets,
    rows::{Filter, Problem},
};
use crate::{
    i18n::{self, tr},
    ui::accessibility,
};

pub(super) struct Table {
    pub(super) widget: gtk::Box,
    pub(super) list: gtk::ListBox,
    problems: Rc<Vec<Problem>>,
    filter: Rc<RefCell<Filter>>,
}

/// Keeps the severity and file columns as wide in every row.
struct Columns {
    severity: gtk::SizeGroup,
    file: gtk::SizeGroup,
}

impl Table {
    pub(super) fn new(problems: Rc<Vec<Problem>>) -> Self {
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.add_css_class("security-table");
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
        accessibility::set_label(&list, &tr("Problems"));
        for problem in problems.iter() {
            list.append(&columns.problem_row(problem));
        }
        list.set_placeholder(Some(&widgets::text(
            &tr("No problems match these filters"),
            "security-empty",
        )));
        widget.append(&list);
        let filter = Rc::new(RefCell::new(Filter::default()));
        let (shown, filtering) = (problems.clone(), filter.clone());
        list.set_filter_func(move |row| {
            shown
                .get(row.index() as usize)
                .is_some_and(|problem| filtering.borrow().shows(problem))
        });
        Self {
            widget,
            list,
            problems,
            filter,
        }
    }

    /// Returns how many problems are left. The first of them is selected when the
    /// selected one is not among them.
    pub(super) fn apply(&self, filter: &Filter) -> usize {
        self.filter.replace(filter.clone());
        self.list.invalidate_filter();
        let shown: Vec<i32> = (0..)
            .zip(self.problems.iter())
            .filter(|(_, problem)| filter.shows(problem))
            .map(|(index, _)| index)
            .collect();
        let selected = self.list.selected_row().map(|row| row.index());
        if selected.is_none_or(|selected| !shown.contains(&selected)) {
            let first = shown
                .first()
                .and_then(|index| self.list.row_at_index(*index));
            self.list.select_row(first.as_ref());
        }
        shown.len()
    }

    pub(super) fn selected(&self) -> Option<Problem> {
        let row = self.list.selected_row()?;
        self.problems.get(row.index() as usize).cloned()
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
