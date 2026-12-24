// SPDX-License-Identifier: MIT

//! Choosing a project from the keyboard, for the project shortcuts.

use std::rc::Rc;

use gtk::{glib, prelude::*};

use super::{dialogs::present, look::show_icon};
use crate::{
    assets::icons,
    i18n::tr,
    services::{fold_for_search, projects::Project},
    ui::{accessibility, controls::modal_layout},
};

/// The dialog's title and button for what the chosen project is for.
pub(crate) struct Purpose {
    pub(crate) title: &'static str,
    pub(crate) confirm: &'static str,
}

struct ProjectRow {
    row: gtk::ListBoxRow,
    project: Project,
    haystack: String,
}

/// Lists every project with a search field; Enter or a double click picks one.
pub(crate) fn choose(
    anchor: &impl IsA<gtk::Widget>,
    purpose: &Purpose,
    chosen: impl Fn(&Project) + 'static,
) {
    let layout = modal_layout(
        icons::FOLDER_PLUS,
        &tr(purpose.title),
        &tr("Type to find a project by name"),
        &tr(purpose.confirm),
    );
    layout.content.add_css_class("open-with-dialog");
    layout.content.set_size_request(440, 400);
    layout.body.set_vexpand(true);
    let search = gtk::SearchEntry::new();
    search.add_css_class("open-with-search");
    search.set_placeholder_text(Some(&tr("Search projects…")));
    accessibility::set_label(&search, &tr("Search projects…"));
    let list = gtk::ListBox::new();
    list.add_css_class("open-with-list");
    accessibility::set_label(&list, &tr("Projects"));
    let rows: Rc<Vec<_>> = Rc::new(super::all().iter().map(project_row).collect());
    for project in rows.iter() {
        list.append(&project.row);
    }
    list.select_row(rows.first().map(|project| &project.row));
    layout.confirm.set_sensitive(!rows.is_empty());
    let scroll = gtk::ScrolledWindow::builder()
        .child(&list)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .build();
    scroll.add_css_class("open-with-scroll");
    layout.body.append(&search);
    layout.body.append(&scroll);
    filter_while_typing(&search, &list, &rows, &layout.confirm);
    let Some(close) = present(anchor, &layout) else {
        return;
    };
    search.grab_focus();
    let confirm = layout.confirm.downgrade();
    search.connect_activate(move |_| click_if_allowed(&confirm));
    let confirm = layout.confirm.downgrade();
    list.set_activate_on_single_click(false);
    list.connect_row_activated(move |_, _| click_if_allowed(&confirm));
    layout.confirm.connect_clicked(move |_| {
        let selected = list.selected_row();
        let project = rows
            .iter()
            .find(|project| Some(&project.row) == selected.as_ref())
            .map(|project| project.project.clone());
        close();
        if let Some(project) = project {
            chosen(&project);
        }
    });
}

fn click_if_allowed(confirm: &glib::WeakRef<gtk::Button>) {
    if let Some(confirm) = confirm.upgrade().filter(gtk::Button::is_sensitive) {
        confirm.emit_clicked();
    }
}

fn project_row(project: &Project) -> ProjectRow {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let icon = gtk::Image::new();
    icon.set_pixel_size(crate::assets::fixed_icon_px(22));
    show_icon(&icon, project);
    content.append(&icon);
    let label = gtk::Label::new(Some(&project.name));
    label.add_css_class("open-with-name");
    label.set_xalign(0.0);
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    content.append(&label);
    let row = gtk::ListBoxRow::builder().child(&content).build();
    row.add_css_class("open-with-row");
    accessibility::set_label(&row, &project.name);
    ProjectRow {
        row,
        haystack: fold_for_search(&project.name),
        project: project.clone(),
    }
}

fn filter_while_typing(
    search: &gtk::SearchEntry,
    list: &gtk::ListBox,
    rows: &Rc<Vec<ProjectRow>>,
    confirm: &gtk::Button,
) {
    let (list, rows, confirm) = (list.downgrade(), rows.clone(), confirm.downgrade());
    search.connect_search_changed(move |search| {
        let query = fold_for_search(search.text().trim());
        let mut first = None;
        for project in rows.iter() {
            let shown = project.haystack.contains(&query);
            project.row.set_visible(shown);
            if shown && first.is_none() {
                first = Some(&project.row);
            }
        }
        if let Some(list) = list.upgrade() {
            list.select_row(first);
        }
        if let Some(confirm) = confirm.upgrade() {
            confirm.set_sensitive(first.is_some());
        }
    });
}
