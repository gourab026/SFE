// SPDX-License-Identifier: MIT

//! Choosing an installed app to keep in a project.

use std::rc::Rc;

use gtk::{gio, prelude::*};

use super::dialogs::present;
use crate::{
    assets::icons,
    i18n::tr,
    services::projects::Item,
    ui::{accessibility, controls::modal_layout},
};

struct AppRow {
    row: gtk::ListBoxRow,
    id: String,
    name: String,
    haystack: String,
}

pub(super) fn show(anchor: &impl IsA<gtk::Widget>, project: &str) {
    let layout = modal_layout(
        icons::APP_WINDOW,
        &tr("Add an app"),
        &tr("It can start together with the project"),
        &tr("Add"),
    );
    layout.content.add_css_class("open-with-dialog");
    layout.content.set_size_request(480, 460);
    layout.body.set_vexpand(true);
    let search = gtk::SearchEntry::new();
    search.add_css_class("open-with-search");
    search.set_placeholder_text(Some(&tr("Search applications…")));
    accessibility::set_label(&search, &tr("Search applications…"));
    let list = gtk::ListBox::new();
    list.add_css_class("open-with-list");
    accessibility::set_label(&list, &tr("Applications"));
    let rows = Rc::new(app_rows());
    for app in rows.iter() {
        list.append(&app.row);
    }
    list.select_row(rows.first().map(|app| &app.row));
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
    search.connect_activate(move |_| {
        if let Some(confirm) = confirm.upgrade().filter(gtk::Button::is_sensitive) {
            confirm.emit_clicked();
        }
    });
    let confirm = layout.confirm.downgrade();
    list.set_activate_on_single_click(false);
    list.connect_row_activated(move |_, _| {
        if let Some(confirm) = confirm.upgrade() {
            confirm.emit_clicked();
        }
    });
    let (anchor, project) = (anchor.as_ref().downgrade(), project.to_owned());
    layout.confirm.connect_clicked(move |_| {
        let selected = list.selected_row();
        let app = rows.iter().find(|app| Some(&app.row) == selected.as_ref());
        if let (Some(app), Some(anchor)) = (app, anchor.upgrade()) {
            let item = Item::app(app.id.clone(), app.name.clone());
            super::add_items(&anchor, &project, vec![item]);
        }
        close();
    });
}

fn app_rows() -> Vec<AppRow> {
    let mut apps: Vec<_> = gio::AppInfo::all()
        .into_iter()
        .filter(|app| app.should_show())
        .filter_map(|app| Some((app.id()?.to_string(), app.display_name().to_string(), app)))
        .collect();
    apps.sort_by_cached_key(|(id, name, _)| (name.to_lowercase(), id.clone()));
    apps.dedup_by(|later, kept| later.0 == kept.0);
    apps.into_iter()
        .map(|(id, name, app)| AppRow {
            row: app_row(&app, &name),
            haystack: format!("{name} {id}").to_lowercase(),
            id,
            name,
        })
        .collect()
}

fn app_row(app: &gio::AppInfo, name: &str) -> gtk::ListBoxRow {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    content.append(&app_icon(app));
    let label = gtk::Label::new(Some(name));
    label.add_css_class("open-with-name");
    label.set_xalign(0.0);
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    content.append(&label);
    let row = gtk::ListBoxRow::builder().child(&content).build();
    row.add_css_class("open-with-row");
    accessibility::set_label(&row, name);
    row
}

pub(super) fn app_icon(app: &impl IsA<gio::AppInfo>) -> gtk::Image {
    let image = match app.as_ref().icon() {
        Some(icon) => gtk::Image::from_gicon(&icon),
        None => crate::assets::primary_icon(icons::APP_WINDOW, 22),
    };
    image.set_pixel_size(crate::assets::fixed_icon_px(22));
    image
}

fn filter_while_typing(
    search: &gtk::SearchEntry,
    list: &gtk::ListBox,
    rows: &Rc<Vec<AppRow>>,
    confirm: &gtk::Button,
) {
    let (list, rows, confirm) = (list.downgrade(), rows.clone(), confirm.downgrade());
    search.connect_search_changed(move |search| {
        let query = search.text().trim().to_lowercase();
        let mut first = None;
        for app in rows.iter() {
            let shown = app.haystack.contains(&query);
            app.row.set_visible(shown);
            if shown && first.is_none() {
                first = Some(&app.row);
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
