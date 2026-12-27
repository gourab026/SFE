// SPDX-License-Identifier: MIT

//! Share on network: off until turned on here, where the share password is set too. An
//! administrator allows it the first time.

use std::{
    cell::Cell,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use gtk::{gio, glib, prelude::*};

use super::install_command::install_command;
use crate::{
    assets::{self, icons},
    i18n::tr,
    services::{
        network_share::{self, Readiness, SetUp, Share},
        package_manager::PackageManager,
    },
    ui::{accessibility, controls::form_password_entry, preferences::PreferenceManager},
};

const TITLE: &str = "Share on network";
const DESCRIPTION: &str = "Add Share on Network… to a folder's menu, under More. It uses Samba, so Windows, Mac, Linux and phones can open the folder. Turning this off stops sharing all your folders.";
const HOMES_WARNING: &str =
    "Your own Samba settings also share your whole home folder with this password.";

struct SharingRow {
    manager: Rc<PreferenceManager>,
    toggle: gtk::Switch,
    controls: gtk::Box,
    status: gtk::Label,
    install: gtk::Box,
    entry: gtk::PasswordEntry,
    save: gtk::Button,
    /// What is shared now, with a way to stop each: a folder that was moved or deleted has no
    /// menu left to stop it from.
    shares: gtk::Box,
    busy: Cell<bool>,
}

/// How things stand, looked up in the background.
struct Standing {
    readiness: Readiness,
    shares: Vec<Share>,
    /// What installs Samba here, when it is missing.
    install: Option<String>,
}

impl Standing {
    fn look() -> Self {
        let readiness = network_share::readiness();
        let shares = match readiness {
            Readiness::Ready | Readiness::Stopped => network_share::shares().unwrap_or_default(),
            Readiness::NoSamba | Readiness::NotSetUp => Vec::new(),
        };
        let install = PackageManager::detect()
            .filter(|_| readiness == Readiness::NoSamba)
            .and_then(|manager| manager.install_command(&["samba"]));
        Self {
            readiness,
            shares,
            install,
        }
    }
}

pub(super) fn append_network_sharing(group: &gtk::Box, manager: &Rc<PreferenceManager>) {
    let (row, toggle) = super::settings_option(
        TITLE,
        DESCRIPTION,
        PreferenceManager::share_on_network(manager),
    );
    let state = Rc::new(SharingRow {
        manager: manager.clone(),
        toggle,
        controls: gtk::Box::new(gtk::Orientation::Vertical, 8),
        status: status_label(),
        install: gtk::Box::new(gtk::Orientation::Vertical, 0),
        entry: form_password_entry(),
        save: gtk::Button::with_label(&tr("Set password")),
        shares: gtk::Box::new(gtk::Orientation::Vertical, 0),
        busy: Cell::new(false),
    });
    state.build();
    group.append(&row);
    group.append(&state.controls);
    state.follow_preference();
    // The row's widgets keep its state, like the other Settings rows.
    let shown = state.clone();
    row.connect_map(move |_| shown.look());
}

fn status_label() -> gtk::Label {
    let label = gtk::Label::new(None);
    label.add_css_class("settings-option-description");
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label
}

impl SharingRow {
    fn build(self: &Rc<Self>) {
        self.controls.add_css_class("settings-row-detail");
        self.entry.set_hexpand(true);
        self.entry
            .set_placeholder_text(Some(&tr("Password for your shared folders")));
        accessibility::set_label(&self.entry, &tr("Password for your shared folders"));
        self.save.add_css_class("settings-action-button");
        self.save.set_valign(gtk::Align::Center);
        self.save.set_sensitive(false);
        self.shares.add_css_class("settings-exclusions-list");
        self.shares.set_overflow(gtk::Overflow::Hidden);
        self.shares.set_visible(false);
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        line.append(&self.entry);
        line.append(&self.save);
        for part in [
            self.status.upcast_ref::<gtk::Widget>(),
            self.install.upcast_ref(),
            line.upcast_ref(),
            self.shares.upcast_ref(),
        ] {
            self.controls.append(part);
        }

        let row = Rc::downgrade(self);
        self.entry.connect_changed(move |_| {
            if let Some(row) = row.upgrade() {
                row.refresh_button();
            }
        });
        let row = Rc::downgrade(self);
        self.entry.connect_activate(move |_| {
            if let Some(row) = row.upgrade() {
                row.set_up();
            }
        });
        let row = Rc::downgrade(self);
        self.save.connect_clicked(move |_| {
            if let Some(row) = row.upgrade() {
                row.set_up();
            }
        });
        let row = Rc::downgrade(self);
        self.toggle.connect_active_notify(move |toggle| {
            if let Some(row) = row.upgrade() {
                row.switched(toggle.is_active());
            }
        });
    }

    fn follow_preference(self: &Rc<Self>) {
        let row = Rc::downgrade(self);
        self.manager.bind_preference(
            &self.toggle,
            PreferenceManager::share_on_network,
            move |toggle, on| {
                if let Some(toggle) = toggle.downcast_ref::<gtk::Switch>() {
                    toggle.set_active(on);
                }
                if let Some(row) = row.upgrade() {
                    row.controls.set_visible(on);
                    row.look();
                }
            },
        );
    }

    fn switched(self: &Rc<Self>, on: bool) {
        if on == self.manager.share_on_network() {
            return;
        }
        if on {
            self.manager.set_share_on_network(true);
            return;
        }
        // The switch only goes off once nothing is shared any more.
        self.run("Stopping…", network_share::remove_ours, |row, stopped| {
            if stopped.is_ok() {
                row.manager.set_share_on_network(false);
            } else {
                row.toggle.set_active(true);
            }
        });
    }

    /// Says what is missing and what is shared.
    fn look(self: &Rc<Self>) {
        if self.manager.share_on_network() {
            self.run("", || Ok(()), |_, _| {});
        }
    }

    /// Runs `change` in the background, then shows how things stand and what went wrong.
    fn run(
        self: &Rc<Self>,
        waiting: &str,
        change: impl FnOnce() -> Result<(), String> + Send + 'static,
        then: impl FnOnce(&Rc<Self>, &Result<(), String>) + 'static,
    ) {
        if self.busy.replace(true) {
            return;
        }
        self.controls.set_sensitive(false);
        self.toggle.set_sensitive(false);
        if !waiting.is_empty() {
            self.status.set_text(&tr(waiting));
        }
        let row = self.clone();
        glib::spawn_future_local(async move {
            let done = gio::spawn_blocking(move || (change(), Standing::look())).await;
            row.busy.set(false);
            row.controls.set_sensitive(true);
            row.toggle.set_sensitive(true);
            let changed = match done {
                Ok((changed, standing)) => {
                    row.show(&standing);
                    changed
                }
                Err(_) => Err("Samba did not accept the change".to_owned()),
            };
            if let Err(error) = &changed {
                row.status.set_text(&tr(error));
            }
            then(&row, &changed);
        });
    }

    fn show(self: &Rc<Self>, standing: &Standing) {
        let readiness = standing.readiness;
        self.status.set_text(&tr(match readiness {
            Readiness::NoSamba => "Sharing needs Samba, which is not installed.",
            Readiness::NotSetUp => {
                "Choose a password for the people who open your folders. An administrator's permission is needed once."
            }
            Readiness::Stopped => "Samba is not running. Set the password again to start it.",
            Readiness::Ready => {
                "Ready. Right-click a folder and choose More, then Share on Network…"
            }
        }));
        self.save.set_label(&tr(if readiness == Readiness::Ready {
            "Change password"
        } else {
            "Set password"
        }));
        self.entry.set_sensitive(readiness != Readiness::NoSamba);
        self.refresh_button();
        self.offer_install(standing.install.as_deref());
        self.show_shares(&standing.shares);
    }

    fn show_shares(self: &Rc<Self>, shares: &[Share]) {
        while let Some(child) = self.shares.first_child() {
            self.shares.remove(&child);
        }
        self.shares.set_visible(!shares.is_empty());
        for share in shares {
            self.shares.append(&self.share_row(share));
        }
    }

    fn share_row(self: &Rc<Self>, share: &Share) -> gtk::Box {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 9);
        row.add_css_class("settings-exclusion-row");
        row.append(&assets::primary_icon(
            icons::NETWORK,
            assets::CHROME_ICON_PX,
        ));
        let folder = super::general::abbreviate_home(&share.folder);
        let label = gtk::Label::new(Some(&format!("{}  ·  {folder}", share.name)));
        label.set_xalign(0.0);
        label.set_hexpand(true);
        label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        row.append(&label);
        let stop = gtk::Button::with_label(&tr("Stop Sharing"));
        stop.add_css_class("settings-action-button");
        stop.set_valign(gtk::Align::Center);
        accessibility::set_label(
            &stop,
            &rust_i18n::t!("Stop sharing %{name}", name = share.name),
        );
        let (state, name) = (Rc::downgrade(self), share.name.clone());
        stop.connect_clicked(move |_| {
            if let Some(state) = state.upgrade() {
                let name = name.clone();
                state.run("Stopping…", move || network_share::remove(&name), |_, _| {});
            }
        });
        row.append(&stop);
        row
    }

    fn offer_install(&self, command: Option<&str>) {
        while let Some(child) = self.install.first_child() {
            self.install.remove(&child);
        }
        if let Some(command) = command {
            self.install.append(&install_command(
                command,
                "Samba is installed. Go back to SFE's settings and set a password.",
                || {},
            ));
        }
    }

    fn refresh_button(&self) {
        let usable = network_share::is_usable_password(&self.entry.text());
        self.save.set_sensitive(usable && !self.busy.get());
    }

    fn set_up(self: &Rc<Self>) {
        let password = self.entry.text().to_string();
        if self.busy.get() || !network_share::is_usable_password(&password) {
            return;
        }
        let shares_homes = Arc::new(AtomicBool::new(false));
        let found = shares_homes.clone();
        self.run(
            "Waiting for the administrator's permission…",
            move || {
                let SetUp { shares_homes } =
                    network_share::set_up(&password).map_err(|error| error.message().to_owned())?;
                found.store(shares_homes, Ordering::Relaxed);
                Ok(())
            },
            move |row, done| {
                if done.is_err() {
                    return;
                }
                row.entry.set_text("");
                if shares_homes.load(Ordering::Relaxed) {
                    let ready = row.status.text();
                    row.status
                        .set_text(&format!("{ready}\n{}", tr(HOMES_WARNING)));
                }
            },
        );
    }
}
