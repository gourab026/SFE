// SPDX-License-Identifier: MIT

//! The Overview start page: how full each drive is and what fills it, a few numbers about
//! this computer, and the way back to recent files and projects.

use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::{Rc, Weak},
};

use gtk::{glib, prelude::*};

use super::{
    SidebarState, drive_dialogs::PropertiesTarget, home_directory, sidebar_devices::DeviceRow,
    system_drives::system_drives,
};
use crate::{
    adapters::mount_watch,
    i18n::tr,
    model::Location,
    ui::{
        disk_space::is_network_mount,
        drive_summary::{self, Change},
        preferences::PreferenceManager,
        projects, security_scan,
        settings::WrapRow,
    },
};

mod free_line;
mod parts;
mod projects_list;
mod recent;
mod stats;
mod storage;

const COLUMN_WIDTH: i32 = 300;

/// Lets the browser view build its pages from this sidebar's state.
pub(super) fn install(state: &Rc<SidebarState>) {
    let weak = Rc::downgrade(state);
    state
        .view
        .set_overview_builder(move |location| match weak.upgrade() {
            Some(state) => match (location.scan_page(), location.project_id()) {
                (Some(page), _) => security_scan::build_page(&state.view, page),
                (None, Some(id)) => projects::build_page(&state.view, id),
                (None, None) => state.overview_page(),
            },
            None => gtk::Box::new(gtk::Orientation::Vertical, 0).upcast(),
        });
}

/// A mounted drive of this computer.
struct Drive {
    name: String,
    /// What a name the user gave it is saved under.
    label_id: Option<String>,
    root: PathBuf,
}

struct Page {
    sidebar: Weak<SidebarState>,
    drives: Vec<Drive>,
    /// The drive that holds the home folder.
    home_drive: PathBuf,
    storage: storage::Storage,
    stats: stats::Stats,
    recent: recent::Recent,
    projects: projects_list::Projects,
}

impl SidebarState {
    fn overview_page(self: &Rc<Self>) -> gtk::Widget {
        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.add_css_class("overview-page");
        let scroll = gtk::ScrolledWindow::builder()
            .child(&content)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .hexpand(true)
            .vexpand(true)
            .build();
        crate::ui::accessibility::set_label(&scroll, &tr("Overview"));

        let (drives, home_drive) = self.overview_drives();
        let page = Rc::new(Page {
            sidebar: Rc::downgrade(self),
            drives,
            home_drive,
            storage: storage::Storage::new(&content),
            stats: stats::Stats::new(&content),
            recent: recent::Recent::default(),
            projects: projects_list::Projects::default(),
        });
        let columns = WrapRow::new(32).aligned_to_top();
        columns.add_css_class("overview-columns");
        page.append_recent(&columns);
        page.append_projects(&columns);
        page.fill_second_column(&columns);
        content.append(&columns);
        page.append_drive_tabs();
        page.follow(&scroll);
        page.look_up_drives();
        drive_summary::load();
        page.show_drives();
        page.measure_trash();
        scroll.upcast()
    }

    /// The drives to choose from, and the one with the home folder.
    fn overview_drives(&self) -> (Vec<Drive>, PathBuf) {
        let mut drives: Vec<_> = system_drives(&home_directory())
            .into_iter()
            .map(|drive| Drive {
                name: drive.name,
                label_id: None,
                root: drive.root,
            })
            .collect();
        let home_drive = drives
            .last()
            .map_or_else(|| PathBuf::from("/"), |drive| drive.root.clone());
        let volumes = self.volume_monitor.volumes();
        let mounts = self.mounts_without_volumes(&volumes);
        let shares = mount_watch::latest();
        let removable = self
            .device_row_groups(volumes, Vec::new(), mounts)
            .into_iter()
            .flatten()
            .filter_map(mounted_drive)
            .filter(|drive| !is_network_mount(&drive.root) && !shares.is_remote_share(&drive.root));
        drives.extend(removable);
        (drives, home_drive)
    }
}

fn mounted_drive(row: DeviceRow) -> Option<Drive> {
    let (name, root, target) = match row {
        DeviceRow::Volume(volume) => (
            volume.name().to_string(),
            volume.get_mount()?.root().path()?,
            PropertiesTarget::Volume(volume),
        ),
        DeviceRow::Mount(name, location, mount) => (
            name,
            location.native_path()?.to_path_buf(),
            PropertiesTarget::Mount(mount),
        ),
        DeviceRow::PasswordDrive(_) => return None,
    };
    Some(Drive {
        name,
        label_id: target.label_id(),
        root,
    })
}

impl Page {
    /// Keeps the page current until `widget`, which also owns it, goes away.
    fn follow(self: &Rc<Self>, widget: &gtk::ScrolledWindow) {
        let weak = Rc::downgrade(self);
        let drives = drive_summary::connect_changed(move |change| {
            let Some(page) = weak.upgrade() else {
                return;
            };
            match change {
                Change::Progress => page.storage.show_progress(),
                Change::State => page.show_drives(),
                Change::Trash => page.measure_trash(),
            }
        });
        let weak = Rc::downgrade(self);
        let projects = projects::connect_changed(move || {
            if let Some(page) = weak.upgrade() {
                page.show_projects();
            }
        });
        let weak = Rc::downgrade(self);
        let scans = security_scan::connect_changed(move || {
            if let Some(page) = weak.upgrade() {
                page.show_scan_changes();
            }
        });
        let owned = RefCell::new(Some((self.clone(), drives, projects, scans)));
        widget.connect_destroy(move |_| {
            owned.borrow_mut().take();
        });
        let weak = Rc::downgrade(self);
        let is_first = Cell::new(true);
        PreferenceManager::shared().bind_preference(
            widget,
            PreferenceManager::free_up_space,
            move |_, _| {
                if !is_first.replace(false)
                    && let Some(page) = weak.upgrade()
                {
                    page.show_drives();
                }
            },
        );
    }

    fn look_up_drives(&self) {
        let chosen = self.chosen_drive().to_path_buf();
        if chosen != self.home_drive {
            drive_summary::look_up(self.home_drive.clone());
        }
        drive_summary::look_up(chosen);
    }

    fn chosen_drive(&self) -> &Path {
        let chosen = drive_summary::chosen();
        self.drives
            .iter()
            .map(|drive| drive.root.as_path())
            .find(|root| chosen.as_deref() == Some(root))
            .unwrap_or(&self.home_drive)
    }

    fn show_drives(self: &Rc<Self>) {
        self.show_storage();
        self.show_changed_files();
        self.show_unused_files();
    }

    fn offers_clean_up(&self) -> bool {
        self.sidebar
            .upgrade()
            .is_some_and(|sidebar| sidebar.preference_manager.free_up_space())
    }

    fn open(&self, location: Location) {
        if let Some(sidebar) = self.sidebar.upgrade() {
            sidebar.browser.navigate_location(location, true);
        }
    }

    fn review_unused_files(&self) {
        if let Some(sidebar) = self.sidebar.upgrade() {
            sidebar.view.free_up_space();
        }
    }

    fn on_click(self: &Rc<Self>, button: &gtk::Button, run: impl Fn(&Rc<Self>) + 'static) {
        let page = Rc::downgrade(self);
        button.connect_clicked(move |_| {
            if let Some(page) = page.upgrade() {
                run(&page);
            }
        });
    }
}

/// `12 December`, in the user's language.
fn day_name(day: crate::services::drive_summary::Day) -> String {
    crate::services::drive_summary::date_of(day).map_or_else(String::new, |date| {
        crate::util::localized_date(&date, &tr("dates.day"))
    })
}

fn today() -> crate::services::drive_summary::Day {
    glib::DateTime::now_local().map_or(0, |now| crate::services::drive_summary::day_of(&now))
}
