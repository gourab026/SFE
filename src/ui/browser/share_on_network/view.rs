// SPDX-License-Identifier: MIT

//! The body of the Share on Network window: what is missing, or who may open the folder and
//! where they find it.

use std::{
    cell::{Cell, RefCell},
    net::Ipv4Addr,
    path::{Path, PathBuf},
    rc::Rc,
};

use gtk::{gio, glib, prelude::*};

use crate::{
    i18n::tr,
    services::{
        lan_share::private_address,
        network_share::{self, Access, Reach, Readiness, Share},
    },
    ui::{
        accessibility,
        controls::{
            ModalLayout, copyable_text, form_check_button, form_entry, form_error_label,
            form_label, segmented_control, set_form_field_error,
        },
    },
};

/// Everything the window shows, looked up in the background.
#[derive(Clone)]
pub(super) struct Found {
    /// The folder with its links followed, or why it can't be shared.
    pub(super) folder: Result<PathBuf, &'static str>,
    pub(super) readiness: Readiness,
    pub(super) shares: Vec<Share>,
    pub(super) reach: Reach,
    pub(super) visitors: bool,
    pub(super) address: Option<Ipv4Addr>,
    pub(super) account: String,
    pub(super) firewall: Option<&'static str>,
}

impl Found {
    fn look(folder: &Path) -> Result<Self, String> {
        let readiness = network_share::readiness();
        let ready = readiness == Readiness::Ready;
        Ok(Self {
            folder: network_share::check(folder).map_err(network_share::Refusal::message),
            readiness,
            shares: if ready {
                network_share::shares()?
            } else {
                Vec::new()
            },
            reach: network_share::reach_of_anyone(folder),
            visitors: ready && network_share::allows_visitors(),
            address: private_address(),
            account: network_share::account().unwrap_or_default(),
            firewall: network_share::firewall_command(),
        })
    }

    fn current(&self) -> Option<&Share> {
        let folder = self.folder.as_ref().ok()?;
        self.shares.iter().find(|share| share.folder == *folder)
    }

    /// Why `Anyone` can't be chosen.
    fn visitors_refused(&self) -> Option<&'static str> {
        if !self.visitors {
            Some("Samba is set up to refuse anyone without a password.")
        } else if self.reach == Reach::Nothing {
            Some(
                "This folder is inside a private folder, so only people with the password can open it.",
            )
        } else {
            None
        }
    }
}

pub(super) struct ShareView {
    folder: PathBuf,
    found: RefCell<Option<Found>>,
    busy: Cell<bool>,
    status: gtk::Label,
    addresses: gtk::Box,
    form: gtk::Box,
    pub(super) name: gtk::Entry,
    name_error: gtk::Label,
    pub(super) with_password: gtk::ToggleButton,
    pub(super) anyone: gtk::ToggleButton,
    pub(super) can_change: gtk::CheckButton,
    note: gtk::Label,
    pub(super) stop: gtk::Button,
    confirm: gtk::Button,
}

impl ShareView {
    pub(super) fn new(layout: &ModalLayout, folder: PathBuf) -> Rc<Self> {
        let (who, choices) = segmented_control(&["With the password", "Anyone"], 0);
        let [with_password, anyone]: [gtk::ToggleButton; 2] =
            choices.try_into().expect("two choices");
        let stop = gtk::Button::with_label(&tr("Stop Sharing"));
        stop.add_css_class("action-dialog-cancel");
        layout.actions.prepend(&stop);
        let view = Rc::new(Self {
            folder,
            found: RefCell::new(None),
            busy: Cell::new(false),
            status: note_label(),
            addresses: gtk::Box::new(gtk::Orientation::Vertical, 8),
            form: gtk::Box::new(gtk::Orientation::Vertical, 8),
            name: form_entry(),
            name_error: form_error_label(),
            with_password,
            anyone,
            can_change: form_check_button(&tr("Can change files")),
            note: note_label(),
            stop,
            confirm: layout.confirm.clone(),
        });
        accessibility::set_label(&view.name, &tr("Name on the network"));
        accessibility::set_label(&who, &tr("Who can open it"));
        for part in [
            form_label(&tr("Name on the network")).upcast_ref::<gtk::Widget>(),
            view.name.upcast_ref(),
            view.name_error.upcast_ref(),
            form_label(&tr("Who can open it")).upcast_ref(),
            who.upcast_ref(),
            view.can_change.upcast_ref(),
            view.note.upcast_ref(),
        ] {
            view.form.append(part);
        }
        for part in [
            view.status.upcast_ref::<gtk::Widget>(),
            view.addresses.upcast_ref(),
            view.form.upcast_ref(),
        ] {
            layout.body.append(part);
        }
        view.connect();
        view.wait("Looking…");
        view
    }

    fn connect(self: &Rc<Self>) {
        let view = Rc::downgrade(self);
        self.name.connect_changed(move |_| {
            if let Some(view) = view.upgrade() {
                view.refresh();
            }
        });
        let view = Rc::downgrade(self);
        self.anyone.connect_toggled(move |_| {
            if let Some(view) = view.upgrade() {
                view.refresh();
            }
        });
        let view = Rc::downgrade(self);
        self.can_change.connect_toggled(move |_| {
            if let Some(view) = view.upgrade() {
                view.refresh();
            }
        });
        let view = Rc::downgrade(self);
        self.stop.connect_clicked(move |_| {
            if let Some(view) = view.upgrade() {
                view.stop_sharing();
            }
        });
    }

    /// Whether the main button opens Settings instead of sharing.
    pub(super) fn needs_settings(&self) -> bool {
        self.found
            .borrow()
            .as_ref()
            .is_some_and(|found| found.folder.is_ok() && found.readiness != Readiness::Ready)
    }

    pub(super) fn look(self: &Rc<Self>) {
        self.run("Looking…", |_| Ok(()));
    }

    /// Runs `change` in the background, then shows how things stand.
    fn run(
        self: &Rc<Self>,
        waiting: &str,
        change: impl FnOnce(&Path) -> Result<(), String> + Send + 'static,
    ) {
        if self.busy.replace(true) {
            return;
        }
        self.wait(waiting);
        let folder = self.folder.clone();
        let view = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || {
                let changed = change(&folder);
                (changed, Found::look(&folder))
            })
            .await;
            let Some(view) = view.upgrade() else {
                return;
            };
            view.busy.set(false);
            match result {
                Ok((changed, Ok(found))) => {
                    view.show(found);
                    if let Err(error) = changed {
                        view.say(&tr(&error));
                    }
                }
                Ok((_, Err(error))) => view.say(&tr(&error)),
                Err(_) => view.say(&tr("Samba did not accept the change")),
            }
        });
    }

    fn wait(&self, text: &str) {
        self.say(&tr(text));
        self.form.set_sensitive(false);
        self.stop.set_sensitive(false);
        self.confirm.set_sensitive(false);
        if self.found.borrow().is_none() {
            self.form.set_visible(false);
            self.stop.set_visible(false);
        }
    }

    fn say(&self, text: &str) {
        self.status.set_text(text);
        self.status.set_visible(!text.is_empty());
    }

    pub(super) fn show(&self, found: Found) {
        let current = found.current().cloned();
        let ready = found.readiness == Readiness::Ready;
        let usable = ready && found.folder.is_ok();
        self.say(&tr(match (&found.folder, ready) {
            (Err(refusal), _) => refusal,
            (_, false) => "Set a password for sharing in Settings first.",
            _ => "",
        }));
        self.form.set_visible(usable);
        self.form.set_sensitive(true);
        self.stop.set_visible(current.is_some());
        self.stop.set_sensitive(true);
        self.confirm.set_visible(found.folder.is_ok());
        self.confirm.set_label(&tr(if !ready {
            "Open Settings"
        } else if current.is_some() {
            "Save"
        } else {
            "Share"
        }));

        let name = current.as_ref().map_or_else(
            || network_share::suggested_name(&self.folder, &found.shares),
            |share| share.name.clone(),
        );
        let refused = found.visitors_refused();
        let open = current
            .as_ref()
            .is_some_and(|share| share.access == Access::Anyone);
        // A share made elsewhere may already be open to anyone.
        self.anyone.set_sensitive(refused.is_none() || open);
        if open {
            self.anyone.set_active(true);
        } else {
            self.with_password.set_active(true);
        }
        self.can_change
            .set_active(current.as_ref().is_some_and(|share| share.can_change));
        self.show_addresses(&found, current.as_ref());
        self.found.replace(Some(found));
        self.name.set_text(&name);
        self.refresh();
    }

    fn show_addresses(&self, found: &Found, current: Option<&Share>) {
        while let Some(child) = self.addresses.first_child() {
            self.addresses.remove(&child);
        }
        self.addresses.set_visible(current.is_some());
        let Some(share) = current else {
            return;
        };
        let Some(address) = found.address else {
            self.add_note(&tr(
                "Connect to a network to open this folder from another device.",
            ));
            return;
        };
        for (system, address) in [
            ("Windows", windows_address(address, &share.name)),
            ("Mac, Linux and phones", url(address, &share.name)),
        ] {
            self.addresses.append(&form_label(&tr(system)));
            self.addresses
                .append(&copyable_text(&address, "Copy link", "Link copied"));
        }
        if share.access == Access::Password {
            self.add_note(&rust_i18n::t!(
                "Sign in as %{account} with the password you set in Settings.",
                account = found.account
            ));
        }
        if let Some(command) = found.firewall {
            self.add_note(&tr(
                "A firewall is on. If other devices can't connect, let Samba through:",
            ));
            self.addresses
                .append(&copyable_text(command, "Copy command", "Command copied"));
        }
    }

    fn add_note(&self, text: &str) {
        let note = note_label();
        note.set_text(text);
        self.addresses.append(&note);
    }

    /// Follows what is typed and chosen.
    fn refresh(&self) {
        let found = self.found.borrow();
        let Some(found) = found.as_ref() else {
            return;
        };
        if found.readiness != Readiness::Ready {
            self.confirm.set_sensitive(found.folder.is_ok());
            return;
        }
        let anyone = self.anyone.is_active();
        // Visitors have the rights of every other account on this computer.
        let changeable = !anyone || found.reach == Reach::Change;
        self.can_change
            .set_sensitive(changeable || self.can_change.is_active());
        let note = if !changeable {
            "Anyone can open these files, but only accounts that may change them on this computer can do so."
        } else if anyone {
            "Everyone on your network can open this folder without a password."
        } else {
            found.visitors_refused().unwrap_or_default()
        };
        self.note.set_text(&tr(note));
        self.note.set_visible(!note.is_empty());

        let wanted = self.wanted();
        let error = name_error(&wanted.name, found);
        set_form_field_error(&self.name, &self.name_error, error);
        let changed = found.current().is_none_or(|current| {
            (&current.name, current.access, current.can_change)
                != (&wanted.name, wanted.access, wanted.can_change)
        });
        self.confirm
            .set_sensitive(error.is_none() && changed && !self.busy.get());
    }

    pub(super) fn wanted(&self) -> Share {
        Share {
            name: self.name.text().trim().to_owned(),
            folder: self.folder.clone(),
            access: if self.anyone.is_active() {
                Access::Anyone
            } else {
                Access::Password
            },
            can_change: self.can_change.is_active(),
            ours: true,
        }
    }

    pub(super) fn submit(self: &Rc<Self>) {
        let wanted = self.wanted();
        let current = self
            .found
            .borrow()
            .as_ref()
            .and_then(|found| found.current().cloned());
        self.run("Sharing…", move |_| match current {
            Some(current) => network_share::replace(&current, &wanted),
            None => network_share::add(&wanted),
        });
    }

    fn stop_sharing(self: &Rc<Self>) {
        let current = self
            .found
            .borrow()
            .as_ref()
            .and_then(|found| found.current().cloned());
        if let Some(share) = current {
            self.run("Stopping…", move |_| network_share::remove(&share.name));
        }
    }
}

fn name_error(name: &str, found: &Found) -> Option<&'static str> {
    let own = found.current().map(|share| share.name.as_str());
    let taken = found
        .shares
        .iter()
        .any(|share| share.name.eq_ignore_ascii_case(name) && Some(share.name.as_str()) != own);
    if taken {
        Some("Another shared folder has this name")
    } else if network_share::is_well_formed(name) {
        None
    } else {
        Some("This name can't be used for a shared folder")
    }
}

fn windows_address(address: Ipv4Addr, name: &str) -> String {
    format!("\\\\{address}\\{name}")
}

fn url(address: Ipv4Addr, name: &str) -> String {
    let name = glib::Uri::escape_string(name, None, false);
    format!("smb://{address}/{name}")
}

fn note_label() -> gtk::Label {
    let label = gtk::Label::new(None);
    label.add_css_class("share-on-network-note");
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label
}

#[cfg(test)]
mod tests;
