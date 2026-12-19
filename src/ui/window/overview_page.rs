// SPDX-License-Identifier: MIT

//! The Overview start page: the usual places, every drive with how full it
//! is, and a few tools. It reuses the sidebar's rows, so drive names, labels
//! and usage bars match the sidebar.

use std::rc::Rc;

use gtk::{glib, prelude::*};

use super::{
    SidebarState, device_labels,
    drive_dialogs::PropertiesTarget,
    home_directory,
    places::{should_show_standard_place, standard_place},
    sidebar_devices::DeviceRow,
    sidebar_places::should_show_recent_place,
    sidebar_rows::{attach_usage_bar, sidebar_button},
};
use crate::{
    assets::icons,
    i18n::tr,
    model::Location,
    ui::{
        projects::{self, Start},
        settings::WrapRow,
    },
};

const QUICK_PLACES: [&str; 6] = [
    "desktop",
    "documents",
    "downloads",
    "music",
    "pictures",
    "videos",
];

/// Lets the browser view build its pages from this sidebar's state.
pub(super) fn install(state: &Rc<SidebarState>) {
    let weak = Rc::downgrade(state);
    state
        .view
        .set_overview_builder(move |location| match weak.upgrade() {
            Some(state) => match location.project_id() {
                Some(id) => projects::build_page(&state.view, id),
                None => state.overview_page(),
            },
            None => gtk::Box::new(gtk::Orientation::Vertical, 0).upcast(),
        });
}

impl SidebarState {
    fn overview_page(self: &Rc<Self>) -> gtk::Widget {
        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.add_css_class("overview-page");
        self.append_overview_places(&section(&content, "Quick access"));
        self.append_overview_projects(&section(&content, "Projects"));
        self.append_overview_drives(&section(&content, "Drives"));
        self.append_overview_tools(&section(&content, "Tools"));
        let scroll = gtk::ScrolledWindow::builder()
            .child(&content)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .hexpand(true)
            .vexpand(true)
            .build();
        crate::ui::accessibility::set_label(&scroll, &tr("Overview"));
        scroll.upcast()
    }

    fn append_overview_places(self: &Rc<Self>, row: &WrapRow) {
        let home = home_directory();
        self.overview_place(row, icons::HOME, &tr("Home"), Location::local(&home));
        for id in QUICK_PLACES {
            if let Some((icon, name, directory)) = standard_place(id)
                && let Some(path) = glib::user_special_dir(directory)
                    .filter(|path| should_show_standard_place(id, path, &home) && path.is_dir())
            {
                self.overview_place(row, icon, &tr(name), Location::local(path));
            }
        }
        if should_show_recent_place(true, self.recent_availability.get()) {
            self.overview_place(
                row,
                icons::CLOCK,
                &tr("Recent"),
                Location::uri("recent:///"),
            );
        }
        self.overview_place(row, icons::TRASH, &tr("Trash"), Location::uri("trash:///"));
    }

    fn overview_place(&self, row: &WrapRow, icon: &str, name: &str, location: Location) {
        let card = card(icon, name);
        self.navigate_on_click(&card, location);
        row.append(&card);
    }

    fn navigate_on_click(&self, card: &gtk::Button, location: Location) {
        let browser = Rc::downgrade(&self.browser);
        card.connect_clicked(move |_| {
            if let Some(browser) = browser.upgrade() {
                browser.navigate_location(location.clone(), true);
            }
        });
    }

    fn append_overview_projects(&self, row: &WrapRow) {
        for project in projects::all().iter() {
            let Some(location) = project.location() else {
                continue;
            };
            let card = card(icons::FOLDER, &project.name);
            if let Some(image) = card
                .child()
                .and_then(|content| content.first_child())
                .and_downcast::<gtk::Image>()
            {
                projects::show_icon(&image, project);
            }
            self.navigate_on_click(&card, location);
            row.append(&card);
        }
        for (label, icon, start) in [
            ("New project…", icons::FOLDER_PLUS, Start::Empty),
            ("Save tabs as project…", icons::APP_WINDOW, Start::Tabs),
        ] {
            let card = card(icon, &tr(label));
            let view = self.view.downgrade();
            card.connect_clicked(move |_| {
                if let Some(view) = view.upgrade() {
                    projects::show_new(&view, start, Vec::new());
                }
            });
            row.append(&card);
        }
    }

    fn append_overview_drives(self: &Rc<Self>, row: &WrapRow) {
        for drive in super::system_drives::system_drives(&home_directory()) {
            let card = card(drive.icon, &drive.name);
            attach_usage_bar(&card, drive.root.clone());
            self.navigate_on_click(&card, Location::local(&drive.root));
            row.append(&card);
        }
        let volumes = self.volume_monitor.volumes();
        let mounts = self.mounts_without_volumes(&volumes);
        let groups = self.device_row_groups(volumes, Vec::new(), mounts);
        for device in groups.into_iter().flatten() {
            if let Some(card) = self.drive_card(device) {
                row.append(&card);
            }
        }
    }

    fn drive_card(self: &Rc<Self>, device: DeviceRow) -> Option<gtk::Button> {
        match device {
            DeviceRow::Volume(volume) => {
                let name = volume.name().to_string();
                let card = card(icons::HARD_DRIVE, &name);
                if let Some(id) = PropertiesTarget::Volume(volume.clone()).label_id() {
                    device_labels::bind_row_label(&card, &self.preference_manager, &id, &name);
                }
                if let Some(path) = volume.get_mount().and_then(|mount| mount.root().path()) {
                    attach_usage_bar(&card, path);
                }
                let browser = Rc::downgrade(&self.browser);
                let view = self.view.clone();
                card.connect_clicked(move |_| match volume.get_mount() {
                    Some(mount) => {
                        if let Some(browser) = browser.upgrade() {
                            super::launch::navigate_to_gio_file(&browser, &mount.root());
                        }
                    }
                    None => view.mount_volume(volume.clone()),
                });
                Some(card)
            }
            DeviceRow::Mount(name, location, mount) => {
                let card = card(icons::HARD_DRIVE, &name);
                if let Some(id) = PropertiesTarget::Mount(mount).label_id() {
                    device_labels::bind_row_label(&card, &self.preference_manager, &id, &name);
                }
                if let Some(path) = location.native_path() {
                    attach_usage_bar(&card, path.to_path_buf());
                }
                self.navigate_on_click(&card, location);
                Some(card)
            }
            // Encrypted drives without a volume are unlocked from the sidebar.
            DeviceRow::PasswordDrive(_) => None,
        }
    }

    fn append_overview_tools(self: &Rc<Self>, row: &WrapRow) {
        if self.preference_manager.free_up_space() {
            let clean = card(icons::HARD_DRIVE, &tr("Free up space…"));
            let view = self.view.clone();
            clean.connect_clicked(move |_| view.free_up_space());
            row.append(&clean);
        }
        let connect = card(icons::NETWORK, &tr("Connect to server…"));
        let weak = Rc::downgrade(self);
        connect.connect_clicked(move |_| {
            if let Some(state) = weak.upgrade() {
                super::network_location::show(&state);
            }
        });
        row.append(&connect);
    }
}

/// A heading and the wrapping row of cards under it.
fn section(content: &gtk::Box, title: &str) -> WrapRow {
    let heading = gtk::Label::new(Some(&tr(title)));
    heading.add_css_class("overview-heading");
    heading.set_xalign(0.0);
    let row = WrapRow::new(10);
    row.add_css_class("overview-cards");
    content.append(&heading);
    content.append(&row);
    row
}

fn card(icon: &str, name: &str) -> gtk::Button {
    let card = sidebar_button(icon, name);
    card.remove_css_class("sidebar-row");
    card.add_css_class("overview-card");
    card
}
