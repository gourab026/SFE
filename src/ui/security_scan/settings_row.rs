// SPDX-License-Identifier: MIT

//! The account's row in Settings, under the switch that turns scans on.

use std::rc::Rc;

use gtk::{glib, prelude::*};

use super::{
    account, connect_changed, is_connected, is_enabled, key_trouble, trouble::Trouble, widgets,
};
use crate::{
    assets::{self, icons},
    i18n::tr,
    model::{Location, ScanPage},
    ui::desktop_integration::set_search_available,
};

/// As large as the logo tiles of the integrations listed below it.
const LOGO_SIZE: i32 = 36;

struct Row {
    row: glib::WeakRef<gtk::Box>,
    status: gtk::Label,
    connect: gtk::Button,
    disconnect: gtk::Button,
}

/// Without `open` no window hosts the page, and nothing can be connected from it.
pub(crate) fn account_row(open: Option<Rc<dyn Fn(Location)>>) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Vertical, 0);
    row.add_css_class("settings-option");
    // One child keeps the logo and the buttons beside the text when a narrow page stacks rows.
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    line.set_hexpand(true);
    row.append(&line);
    let logo = assets::blank_icon(LOGO_SIZE);
    logo.set_icon_name(Some(icons::SENTRINT));
    logo.set_valign(gtk::Align::Center);
    line.append(&logo);
    let copy = gtk::Box::new(gtk::Orientation::Vertical, 2);
    copy.set_hexpand(true);
    copy.set_valign(gtk::Align::Center);
    copy.append(&widgets::text("Sentrint", "settings-option-title"));
    let status = widgets::text("", "settings-option-description");
    copy.append(&status);
    line.append(&copy);
    let connect = widgets::button("Connect…");
    connect.add_css_class("primary");
    connect.set_sensitive(open.is_some());
    connect.connect_clicked(move |_| {
        if let (Some(open), Some(page)) = (&open, Location::for_scan_page(ScanPage::Connect(None)))
        {
            open(page);
        }
    });
    let disconnect = widgets::button("Disconnect");
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    actions.set_valign(gtk::Align::Center);
    actions.append(&connect);
    actions.append(&disconnect);
    line.append(&actions);
    let state = Rc::new(Row {
        row: row.downgrade(),
        status,
        connect,
        disconnect,
    });
    state.sync();
    let weak = Rc::downgrade(&state);
    state.disconnect.connect_clicked(move |button| {
        if let Some(state) = weak.upgrade() {
            button.set_sensitive(false);
            glib::spawn_future_local(state.disconnect());
        }
    });
    let watched = state;
    let watch = std::cell::RefCell::new(Some(connect_changed(move || watched.sync())));
    row.connect_destroy(move |_| {
        watch.borrow_mut().take();
    });
    row
}

impl Row {
    fn sync(&self) {
        let Some(row) = self.row.upgrade() else {
            return;
        };
        set_search_available(&row, is_enabled());
        self.status.set_text(&widgets::account_status());
        self.connect
            .set_visible(!is_connected() || key_trouble().is_some());
        self.disconnect.set_visible(is_connected());
    }

    async fn disconnect(self: Rc<Self>) {
        let answer = account::disconnect().await;
        self.disconnect.set_sensitive(true);
        if let Err(trouble) = answer
            && trouble != Trouble::Outdated
        {
            self.status.set_text(&tr(trouble.explanation().title));
        }
    }
}
