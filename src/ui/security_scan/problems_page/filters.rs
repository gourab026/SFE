// SPDX-License-Identifier: MIT

//! The search field and the three lists that narrow the table.

use gtk::prelude::*;

use super::{
    super::widgets,
    cards::folder_name,
    rows::{Filter, folders},
};
use crate::{
    i18n::tr,
    services::sentrint::{Category, Finding, Severity},
    ui::{accessibility, controls::form_entry, settings::WrapRow},
};

const SEVERITIES: [Severity; 4] = [
    Severity::Critical,
    Severity::High,
    Severity::Medium,
    Severity::Low,
];
const CATEGORIES: [(Category, &str); 3] = [
    (Category::Code, "Code"),
    (Category::Secret, "Secrets"),
    (Category::Dependency, "Packages"),
];

pub(super) struct Filters {
    pub(super) widget: WrapRow,
    pub(super) search: gtk::Entry,
    pub(super) severity: gtk::DropDown,
    pub(super) category: gtk::DropDown,
    pub(super) folder: gtk::DropDown,
    pub(super) clear: gtk::Button,
    showing: gtk::Label,
    folders: Vec<String>,
}

impl Filters {
    pub(super) fn new(findings: &[Finding]) -> Self {
        let widget = WrapRow::new(8);
        widget.add_css_class("security-filters");
        let search = form_entry();
        let hint = tr("Search problems or files");
        search.set_placeholder_text(Some(&hint));
        accessibility::set_label(&search, &hint);
        search.set_width_chars(26);
        widget.append(&search);
        let severity = list(
            "Severity",
            "Any severity",
            SEVERITIES.map(widgets::severity_name).to_vec(),
        );
        let category = list(
            "Type",
            "Any type",
            CATEGORIES.map(|(_, name)| tr(name)).to_vec(),
        );
        let folders: Vec<String> = folders(findings)
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        let names = folders.iter().map(|folder| folder_name(folder)).collect();
        let folder = list("Folder", "Any folder", names);
        for choice in [&severity, &category, &folder] {
            widget.append(choice);
        }
        let clear = widgets::link("Clear filters");
        widget.append(&clear);
        let showing = widgets::text("", "security-detail");
        showing.set_wrap(false);
        showing.set_valign(gtk::Align::Center);
        widget.append(&showing);
        Self {
            widget,
            search,
            severity,
            category,
            folder,
            clear,
            showing,
            folders,
        }
    }

    pub(super) fn read(&self) -> Filter {
        let chosen = |list: &gtk::DropDown| (list.selected() as usize).checked_sub(1);
        Filter {
            text: self.search.text().into(),
            severity: chosen(&self.severity).and_then(|index| SEVERITIES.get(index).copied()),
            category: chosen(&self.category)
                .and_then(|index| CATEGORIES.get(index).map(|(category, _)| *category)),
            folder: chosen(&self.folder).and_then(|index| self.folders.get(index).cloned()),
        }
    }

    pub(super) fn show(&self, filter: &Filter) {
        if self.search.text() != filter.text {
            self.search.set_text(&filter.text);
        }
        let position = |found: Option<usize>| found.map_or(0, |index| index as u32 + 1);
        self.severity.set_selected(position(
            SEVERITIES
                .iter()
                .position(|severity| Some(*severity) == filter.severity),
        ));
        self.category.set_selected(position(
            CATEGORIES
                .iter()
                .position(|(category, _)| Some(*category) == filter.category),
        ));
        self.folder.set_selected(position(
            self.folders
                .iter()
                .position(|folder| Some(folder) == filter.folder.as_ref()),
        ));
        self.clear.set_visible(!filter.is_empty());
    }

    pub(super) fn show_count(&self, shown: usize, total: usize) {
        self.showing.set_text(&rust_i18n::t!(
            "Showing %{shown} of %{total}",
            shown = shown,
            total = total
        ));
    }
}

fn list(name: &str, any: &str, entries: Vec<String>) -> gtk::DropDown {
    let any = tr(any);
    let entries: Vec<&str> = std::iter::once(any.as_str())
        .chain(entries.iter().map(String::as_str))
        .collect();
    let list = gtk::DropDown::from_strings(&entries);
    list.add_css_class("form-control");
    accessibility::set_label(&list, &tr(name));
    list
}
