// SPDX-License-Identifier: MIT

//! The Connect to server fields: a type, a server name and a few optional
//! details, with the address they make shown underneath.

use std::rc::Rc;

use gtk::prelude::*;

use super::address::{self, AddressError, ServerForm, ServerKind};
use crate::{
    i18n,
    ui::controls::{form_check_button, form_entry, form_label},
};

/// Larger files are not an SSH config anyone wrote by hand.
const SSH_CONFIG_LIMIT: u64 = 256 * 1024;

pub(super) struct ServerFields {
    pub(super) root: gtk::Box,
    kind: gtk::DropDown,
    pub(super) server: gtk::Entry,
    port: gtk::Entry,
    port_group: gtk::Box,
    folder: gtk::Entry,
    user: gtk::Entry,
    encrypted: gtk::CheckButton,
    plain_warning: gtk::Label,
    ssh_hosts: gtk::FlowBox,
    preview: gtk::Label,
}

fn labelled(label: &str, control: &(impl IsA<gtk::Widget> + IsA<gtk::Accessible>)) -> gtk::Box {
    let group = gtk::Box::new(gtk::Orientation::Vertical, 5);
    let label = form_label(&i18n::tr(label));
    crate::ui::accessibility::set_labelled_by(control, &[label.upcast_ref()]);
    group.append(&label);
    group.append(control);
    group
}

fn note(class: &str) -> gtk::Label {
    let label = gtk::Label::new(None);
    label.add_css_class(class);
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label.set_max_width_chars(1);
    label.set_hexpand(true);
    label
}

fn kind_selector() -> gtk::DropDown {
    let labels: Vec<String> = ServerKind::ALL
        .iter()
        .map(|kind| i18n::tr(kind.label()))
        .collect();
    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
    let selector = gtk::DropDown::from_strings(&labels);
    selector.add_css_class("form-control");
    selector
}

impl ServerFields {
    pub(super) fn build() -> Rc<Self> {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 10);
        root.add_css_class("authentication-fields");
        let kind = kind_selector();
        let server = form_entry();
        server.set_placeholder_text(Some(&i18n::tr("Name or IP address, or paste an address")));
        let ssh_hosts = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .column_spacing(6)
            .row_spacing(6)
            .max_children_per_line(8)
            .build();
        ssh_hosts.add_css_class("server-suggestions");
        let folder = form_entry();
        folder.set_hexpand(true);
        let port = form_entry();
        port.set_width_chars(6);
        port.set_input_purpose(gtk::InputPurpose::Digits);
        let port_group = labelled("Port", &port);
        let details = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        details.append(&labelled("Folder or share", &folder));
        details.append(&port_group);
        let user = form_entry();
        user.set_placeholder_text(Some(&i18n::tr("Optional")));
        let encrypted = form_check_button(&i18n::tr("Encrypted connection"));
        encrypted.set_active(true);
        let plain_warning = note("server-plain-warning");
        plain_warning.set_text(&i18n::tr(
            "Without encryption, others on the network can read your password.",
        ));
        let preview = note("server-address-preview");
        root.append(&labelled("Connect to", &kind));
        root.append(&labelled("Server", &server));
        root.append(&ssh_hosts);
        root.append(&details);
        root.append(&labelled("User name", &user));
        root.append(&encrypted);
        root.append(&plain_warning);
        root.append(&preview);
        let fields = Rc::new(Self {
            root,
            kind,
            server,
            port,
            port_group,
            folder,
            user,
            encrypted,
            plain_warning,
            ssh_hosts,
            preview,
        });
        fields.offer_ssh_hosts(&read_ssh_hosts());
        fields.refresh_on_change();
        fields.refresh();
        fields
    }

    fn kind(&self) -> ServerKind {
        ServerKind::ALL
            .get(self.kind.selected() as usize)
            .copied()
            .unwrap_or(ServerKind::Windows)
    }

    /// The address to open, from what is typed now.
    pub(super) fn address(&self) -> Result<String, AddressError> {
        let (server, port, folder, user) = (
            self.server.text(),
            self.port.text(),
            self.folder.text(),
            self.user.text(),
        );
        address::build(&ServerForm {
            kind: self.kind(),
            encrypted: self.encrypted.is_active(),
            server: &server,
            port: &port,
            folder: &folder,
            user: &user,
        })
    }

    pub(super) fn typed_anything(&self) -> bool {
        [&self.server, &self.folder, &self.user, &self.port]
            .iter()
            .any(|entry| !entry.text().trim().is_empty())
    }

    /// The entry a mistake belongs to.
    pub(super) fn field_for(&self, error: AddressError) -> &gtk::Entry {
        match error {
            AddressError::BadPort => &self.port,
            AddressError::NoFolder => &self.folder,
            AddressError::NoServer | AddressError::BadServer => &self.server,
        }
    }

    pub(super) fn entries(&self) -> [&gtk::Entry; 4] {
        [&self.server, &self.port, &self.folder, &self.user]
    }

    /// Hides what does not apply to the chosen type and updates the preview.
    fn refresh(&self) {
        let kind = self.kind();
        let encrypted = self.encrypted.is_active() || !kind.offers_encryption();
        self.port_group.set_visible(kind.has_port());
        let port_hint = kind.default_port(encrypted).map(|port| port.to_string());
        self.port.set_placeholder_text(port_hint.as_deref());
        self.encrypted.set_visible(kind.offers_encryption());
        self.plain_warning.set_visible(!encrypted);
        let folder_hint = if kind == ServerKind::Nfs {
            "/srv/share".to_owned()
        } else {
            i18n::tr("Optional")
        };
        self.folder.set_placeholder_text(Some(&folder_hint));
        self.ssh_hosts
            .set_visible(kind == ServerKind::Ssh && self.ssh_hosts.first_child().is_some());
        match self.address() {
            Ok(address) if !self.server.text().trim().is_empty() => {
                self.preview
                    .set_text(&rust_i18n::t!("Opens %{address}", address = address));
                self.preview.set_visible(true);
            }
            _ => self.preview.set_visible(false),
        }
    }

    fn refresh_on_change(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        let refresh = move || {
            if let Some(fields) = weak.upgrade() {
                fields.refresh();
            }
        };
        for entry in self.entries() {
            let refresh = refresh.clone();
            entry.connect_changed(move |_| refresh());
        }
        let on_kind = refresh.clone();
        self.kind.connect_selected_notify(move |_| on_kind());
        self.encrypted.connect_toggled(move |_| refresh());
    }

    /// One button per SSH host, which fills in the Server field.
    fn offer_ssh_hosts(self: &Rc<Self>, hosts: &[String]) {
        if hosts.is_empty() {
            return;
        }
        let label = gtk::Label::new(Some(&i18n::tr("From your SSH settings:")));
        label.add_css_class("server-address-preview");
        self.ssh_hosts.append(&label);
        if let Some(child) = label.parent() {
            child.set_focusable(false);
        }
        for host in hosts {
            let button = gtk::Button::with_label(host);
            button.add_css_class("server-suggestion");
            let server = self.server.downgrade();
            let host = host.clone();
            button.connect_clicked(move |_| {
                if let Some(server) = server.upgrade() {
                    server.set_text(&host);
                    server.grab_focus();
                    server.set_position(-1);
                }
            });
            self.ssh_hosts.append(&button);
            // Only the button takes focus, not the box's cell around it.
            if let Some(child) = button.parent() {
                child.set_focusable(false);
            }
        }
    }
}

/// Host names from `~/.ssh/config`; nothing if it is missing or unusual.
fn read_ssh_hosts() -> Vec<String> {
    let path = gtk::glib::home_dir().join(".ssh/config");
    let small =
        std::fs::metadata(&path).is_ok_and(|meta| meta.is_file() && meta.len() <= SSH_CONFIG_LIMIT);
    if !small {
        return Vec::new();
    }
    std::fs::read_to_string(path)
        .map(|config| address::ssh_hosts(&config))
        .unwrap_or_default()
}
