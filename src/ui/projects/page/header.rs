// SPDX-License-Identifier: MIT

//! The project's name, and what can be done with the project as a whole.

use std::rc::{Rc, Weak};

use gtk::prelude::*;

use super::{Page, items, menu::Menu, on_click, stages, text_button};
use crate::{
    assets::icons,
    i18n::tr,
    services::projects::Project,
    ui::{
        accessibility,
        controls::pane_header_action,
        projects::{app_picker, dialogs, edit_dialog, look},
        settings::WrapRow,
    },
};

const NAME_WIDTH: i32 = 220;

pub(super) struct Header {
    icon: gtk::Image,
    title: gtk::Label,
}

impl Header {
    pub(super) fn new(body: &gtk::Box, page: &Weak<Page>) -> Self {
        let icon = crate::assets::primary_icon(icons::FOLDER, 28);
        let title = gtk::Label::new(None);
        title.add_css_class("project-title");
        title.set_xalign(0.0);
        title.set_hexpand(true);
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let name = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        name.set_width_request(NAME_WIDTH);
        name.set_hexpand(true);
        name.append(&icon);
        name.append(&title);
        let row = WrapRow::new(12);
        row.append(&name);
        row.append(&buttons(page));
        body.append(&row);
        Self { icon, title }
    }

    pub(super) fn show(&self, project: &Project) {
        look::show_icon(&self.icon, project);
        self.title.set_text(&project.name);
    }
}

fn buttons(page: &Weak<Page>) -> gtk::Box {
    let search = text_button("Search in project…");
    on_click(&search, page, |page, _| {
        page.window_action("search-project");
    });
    let add = text_button("Add");
    on_click(&add, page, show_add_menu);
    let more = gtk::Button::builder()
        .child(&crate::assets::primary_icon(icons::ELLIPSIS, 16))
        .has_frame(false)
        .build();
    pane_header_action(&more);
    accessibility::set_tooltip_and_label(&more, &tr("More"));
    on_click(&more, page, show_more_menu);
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    for button in [&search, &add, &more] {
        buttons.append(button);
    }
    buttons
}

fn show_add_menu(page: &Rc<Page>, button: &gtk::Button) {
    let menu = Menu::new(page);
    let anchor = button.clone();
    menu.add(&tr("Add folder…"), move |page| {
        let page = Rc::downgrade(page);
        dialogs::choose_folder(&anchor, "Add folder", move |location| {
            items::add_locations(&page, vec![location], true);
        });
    });
    let anchor = button.clone();
    menu.add(&tr("Add files…"), move |page| {
        let page = Rc::downgrade(page);
        dialogs::choose_files(&anchor, "Add files", move |locations| {
            items::add_locations(&page, locations, false);
        });
    });
    let anchor = button.clone();
    menu.add(&tr("Add app…"), move |page| {
        app_picker::show(&anchor, &page.id);
    });
    let anchor = button.clone();
    menu.add(&tr("Add link…"), move |page| {
        dialogs::add_link(&anchor, &page.id);
    });
    menu.show(button);
}

fn show_more_menu(page: &Rc<Page>, button: &gtk::Button) {
    let menu = Menu::new(page);
    let anchor = button.clone();
    menu.add(&tr("Edit…"), move |page| {
        if let Some(project) = page.project() {
            edit_dialog::show_edit(&anchor, &project);
        }
    });
    let anchor = button.clone();
    menu.add(&tr("Set stages…"), move |page| {
        stages::edit(page, &anchor)
    });
    let anchor = button.clone();
    menu.add(&tr("Delete…"), move |page| {
        if let Some(project) = page.project() {
            dialogs::confirm_delete(&anchor, &project);
        }
    });
    menu.show(button);
}
