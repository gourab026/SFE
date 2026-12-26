// SPDX-License-Identifier: MIT

//! Every place, drive, project and tag of the sidebar as quick menu rows, also
//! those hidden from the sidebar.

use std::rc::Rc;

use gtk::{gio::prelude::*, glib};

use super::{
    SidebarState, device_labels, device_release,
    drive_dialogs::PropertiesTarget,
    gio_devices::orphaned_password_drives,
    home_directory, network_location,
    places::{should_show_standard_place, standard_place},
    sidebar_devices::{DeviceRow, is_network_share},
    sidebar_places::should_show_recent_place,
    system_drives::SystemDrive,
};
use crate::{
    assets::icons,
    i18n::tr,
    model::Location,
    ui::{
        browser::{BrowserView, compact_display_path},
        projects,
        quick_menu::{Row, RowIcon, Section},
        tag_colours,
    },
};

const FOLDERS: [&str; 6] = [
    "desktop",
    "documents",
    "downloads",
    "music",
    "pictures",
    "videos",
];

fn go_to(view: &BrowserView, location: Location) -> impl Fn() + 'static {
    let view = view.downgrade();
    move || {
        if let Some(view) = view.upgrade() {
            view.navigate_location(location.clone());
        }
    }
}

impl SidebarState {
    /// `system_drives` are read elsewhere, since finding them asks the disk.
    pub(super) fn quick_places(&self, system_drives: &[SystemDrive]) -> Vec<Section> {
        let mut sections = vec![(tr("Places"), self.quick_standard_places())];
        sections.extend(self.quick_pins());
        sections.extend([
            (tr("Drives"), self.quick_drives(system_drives)),
            (tr("Projects"), self.quick_projects()),
        ]);
        sections
            .into_iter()
            .filter(|(_, rows)| !rows.is_empty())
            .map(|(heading, rows)| Section::new(heading, rows))
            .collect()
    }

    pub(super) fn quick_tags(&self) -> Vec<Row> {
        tag_colours::in_use()
            .iter()
            .filter_map(|colour| {
                let location = Location::tag_view(colour.id())?;
                let hex = tag_colours::hex(colour).to_owned();
                Some(
                    Row::command(tr(colour.name()), go_to(&self.view, location))
                        .icon(RowIcon::Tinted(icons::TAG_DOT, hex)),
                )
            })
            .collect()
    }

    /// The dialog behind the sidebar's "Connect to server…".
    pub(super) fn connect_to_server(self: &Rc<Self>) {
        network_location::show(self);
    }

    fn place(&self, icon: &'static str, name: impl Into<String>, location: Location) -> Row {
        let detail = location
            .native_path()
            .map(|_| compact_display_path(&location))
            .unwrap_or_default();
        Row::command(name, go_to(&self.view, location))
            .icon(RowIcon::Named(icon))
            .detail(detail)
    }

    fn quick_standard_places(&self) -> Vec<Row> {
        let home = home_directory();
        let mut rows = vec![
            self.place(icons::LIBRARY, tr("Overview"), Location::overview()),
            self.place(icons::HOME, tr("Home"), Location::local(&home)),
        ];
        rows.extend(FOLDERS.into_iter().filter_map(|id| {
            let (icon, name, directory) = standard_place(id)?;
            let path = glib::user_special_dir(directory)
                .filter(|path| should_show_standard_place(id, path, &home))?;
            Some(self.place(icon, tr(name), Location::local(path)))
        }));
        if should_show_recent_place(true, self.recent_availability.get()) {
            rows.push(self.place(icons::CLOCK, tr("Recent"), Location::uri("recent:///")));
        }
        rows.push(self.place(icons::NETWORK, tr("Network"), Location::uri("network:///")));
        rows.push(self.place(icons::TRASH, tr("Trash"), Location::uri("trash:///")));
        rows
    }

    /// The user's own sections, then the folders in none of them.
    fn quick_pins(&self) -> Vec<(String, Vec<Row>)> {
        let own: Vec<_> = {
            let shown = self.sections_shown.borrow();
            shown.0.iter().map(|section| Some(section.id)).collect()
        };
        let pins = self.listed_pins();
        own.into_iter()
            .chain([None])
            .map(|section| {
                let rows = pins
                    .iter()
                    .filter(|pin| pin.section == section)
                    .map(|pin| self.place(icons::FOLDER, &pin.name, pin.location.clone()))
                    .collect();
                (self.section_heading(section), rows)
            })
            .collect()
    }

    fn quick_projects(&self) -> Vec<Row> {
        let all = projects::all();
        let list = self.place(icons::LIST, tr("All projects"), Location::projects());
        all.iter()
            .filter_map(|project| {
                let icon = projects::icon_name_of(&project.id);
                Some(self.place(icon, &project.name, project.location()?))
            })
            .chain((!all.is_empty()).then_some(list))
            .collect()
    }

    fn quick_drives(&self, system_drives: &[SystemDrive]) -> Vec<Row> {
        let volumes = self.volume_monitor.volumes();
        let mounts = self.mounts_without_volumes(&volumes);
        let password_drives =
            orphaned_password_drives(&volumes, &self.volume_monitor.connected_drives());
        let system = system_drives
            .iter()
            .map(|drive| self.place(drive.icon, &drive.name, Location::local(&drive.root)));
        let removable = self
            .device_row_groups(volumes, password_drives, mounts)
            .into_iter()
            .flatten()
            .filter_map(|row| self.quick_drive(row));
        system.chain(removable).collect()
    }

    /// `None` while the drive is being ejected, as its sidebar row is off then too.
    fn quick_drive(&self, row: DeviceRow) -> Option<Row> {
        match row {
            DeviceRow::Volume(volume) => {
                if device_release::is_pending(&device_release::ids_for_volume(&volume)) {
                    return None;
                }
                let name =
                    self.drive_name(&PropertiesTarget::Volume(volume.clone()), &volume.name());
                Some(self.drive(name, move |view| match volume.get_mount() {
                    Some(mount) => {
                        super::launch::navigate_to_gio_file(&view.browser(), &mount.root());
                    }
                    None => view.mount_volume(volume.clone()),
                }))
            }
            DeviceRow::PasswordDrive(drive) => {
                if device_release::is_pending(&device_release::ids_for_drive(&drive)) {
                    return None;
                }
                Some(self.drive(drive.name().to_string(), move |view| {
                    view.start_password_drive(drive.clone(), true);
                }))
            }
            DeviceRow::Mount(name, location, _) if is_network_share(&location) => {
                Some(self.place(icons::NETWORK, name, location))
            }
            DeviceRow::Mount(name, location, mount) => {
                if device_release::is_pending(&device_release::ids_for_mount(&mount)) {
                    return None;
                }
                let name = self.drive_name(&PropertiesTarget::Mount(mount), &name);
                Some(self.place(icons::HARD_DRIVE, name, location))
            }
        }
    }

    fn drive_name(&self, target: &PropertiesTarget, system_name: &str) -> String {
        let id = target.label_id();
        device_labels::display_name(&self.preference_manager, id.as_deref(), system_name)
    }

    fn drive(&self, name: String, open: impl Fn(&BrowserView) + 'static) -> Row {
        let view = self.view.downgrade();
        Row::command(name, move || {
            if let Some(view) = view.upgrade() {
                open(&view);
            }
        })
        .icon(RowIcon::Named(icons::HARD_DRIVE))
    }
}
