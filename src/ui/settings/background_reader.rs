// SPDX-License-Identifier: MIT

//! The row of a feature that reads files in the background. It stays off
//! until the user accepts a warning about what the stored index can hold; then
//! it lists the folders to read, shows progress and offers Pause.

use std::{cell::RefCell, path::Path, rc::Rc, time::Duration};

use gtk::{gio, glib, prelude::*};

use crate::{
    assets::icons,
    i18n::tr,
    services::background_index::{Progress, ReaderStatus},
    ui::{background_readers::ReaderSlot, preferences::PreferenceManager},
};

const STATUS_REFRESH: Duration = Duration::from_secs(1);

/// What one background reader row says and which settings it drives.
pub(super) struct ReaderRowSpec {
    pub(super) title: &'static str,
    pub(super) description: &'static str,
    pub(super) warning: &'static str,
    /// Shown while the models it needs are missing.
    pub(super) needs_models: &'static str,
    pub(super) no_folders: &'static str,
    pub(super) choose_folder: &'static str,
    pub(super) starting: &'static str,
    pub(super) reading: fn(&Progress) -> String,
    pub(super) done: fn(usize) -> String,
    pub(super) slot: &'static ReaderSlot,
    pub(super) enabled: fn(&PreferenceManager) -> bool,
    pub(super) set_enabled: fn(&PreferenceManager, bool),
    pub(super) folders: fn(&PreferenceManager) -> Vec<String>,
    pub(super) set_folders: fn(&PreferenceManager, Vec<String>),
    pub(super) models_installed: fn() -> bool,
}

pub(super) struct ReaderRow {
    spec: &'static ReaderRowSpec,
    manager: Rc<PreferenceManager>,
    toggle: gtk::Switch,
    detail: gtk::Label,
    confirmation: gtk::Box,
    controls: gtk::Box,
    folders: gtk::Box,
    status: gtk::Label,
    pause: gtk::Button,
    /// Refreshes the status line while the row is on screen.
    ticker: RefCell<Option<glib::SourceId>>,
}

pub(super) fn append_reader_row(
    group: &gtk::Box,
    spec: &'static ReaderRowSpec,
    manager: &Rc<PreferenceManager>,
) {
    let (row, state) = reader_row(spec, manager);
    group.append(&row);
    group.append(&state.confirmation);
    group.append(&state.controls);
    // Keeps the row's state as long as its widgets, like the other Settings rows.
    let shown = state.clone();
    row.connect_map(move |_| shown.watch_status());
    let hidden = Rc::downgrade(&state);
    row.connect_unmap(move |_| {
        if let Some(row) = hidden.upgrade() {
            row.stop_watching();
        }
    });
}

pub(super) fn reader_row(
    spec: &'static ReaderRowSpec,
    manager: &Rc<PreferenceManager>,
) -> (gtk::Box, Rc<ReaderRow>) {
    let (row, toggle) =
        super::settings_option(spec.title, spec.description, (spec.enabled)(manager));
    let detail = description_label(spec.needs_models);
    if let Some(copy) = row.first_child().and_downcast::<gtk::Box>() {
        copy.append(&detail);
    }
    let state = Rc::new(ReaderRow {
        spec,
        manager: manager.clone(),
        toggle,
        detail,
        confirmation: gtk::Box::new(gtk::Orientation::Vertical, 8),
        controls: gtk::Box::new(gtk::Orientation::Vertical, 8),
        folders: gtk::Box::new(gtk::Orientation::Vertical, 0),
        status: description_label(""),
        pause: action_button("Pause"),
        ticker: RefCell::new(None),
    });
    state.build_confirmation();
    state.build_controls();
    let switched = state.weak(ReaderRow::switched);
    state.toggle.connect_active_notify(move |_| switched());
    state.refresh();
    (row, state)
}

impl ReaderRow {
    /// A handler that does nothing once the row is gone, so widgets do not keep it alive.
    fn weak(self: &Rc<Self>, action: impl Fn(&Rc<Self>) + 'static) -> impl Fn() + 'static {
        let row = Rc::downgrade(self);
        move || {
            if let Some(row) = row.upgrade() {
                action(&row);
            }
        }
    }

    fn build_confirmation(self: &Rc<Self>) {
        self.confirmation.add_css_class("integration-confirmation");
        self.confirmation.add_css_class("settings-row-detail");
        self.confirmation.set_visible(false);
        self.confirmation
            .append(&description_label(self.spec.warning));
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        buttons.set_halign(gtk::Align::End);
        let cancel = gtk::Button::with_label(&tr("Cancel"));
        cancel.add_css_class("action-dialog-cancel");
        let accept = gtk::Button::with_label(&tr("Turn on"));
        accept.add_css_class("action-dialog-confirm");
        buttons.append(&cancel);
        buttons.append(&accept);
        self.confirmation.append(&buttons);
        let dismiss = self.weak(|row| row.confirmation.set_visible(false));
        cancel.connect_clicked(move |_| dismiss());
        let turn_on = self.weak(ReaderRow::accept);
        accept.connect_clicked(move |_| turn_on());
    }

    fn build_controls(self: &Rc<Self>) {
        self.controls.add_css_class("settings-row-detail");
        let list = gtk::ScrolledWindow::builder()
            .child(&self.folders)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::Automatic)
            .max_content_height(180)
            .propagate_natural_height(true)
            .build();
        list.add_css_class("settings-exclusions-list");
        self.controls.append(&list);
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        self.status.set_hexpand(true);
        self.status.set_valign(gtk::Align::Center);
        let add = action_button("Add folder…");
        actions.append(&self.status);
        actions.append(&add);
        actions.append(&self.pause);
        self.controls.append(&actions);
        let choose = self.weak(ReaderRow::choose_folder);
        add.connect_clicked(move |_| choose());
        let pause = self.weak(ReaderRow::toggle_pause);
        self.pause.connect_clicked(move |_| pause());
    }

    fn is_on(&self) -> bool {
        (self.spec.enabled)(&self.manager)
    }

    fn set_on(&self, on: bool) {
        (self.spec.set_enabled)(&self.manager, on);
        self.spec.slot.apply(&self.manager);
    }

    /// Turning on waits for the warning to be accepted; turning off deletes the index.
    fn switched(self: &Rc<Self>) {
        let on = self.toggle.is_active();
        if on == self.is_on() {
            return;
        }
        if on {
            self.toggle.set_active(false);
            self.confirmation.set_visible(true);
            return;
        }
        self.set_on(false);
        self.refresh();
    }

    fn accept(self: &Rc<Self>) {
        self.confirmation.set_visible(false);
        self.set_on(true);
        self.toggle.set_active(true);
        self.refresh();
    }

    fn refresh(self: &Rc<Self>) {
        self.controls.set_visible(self.is_on());
        self.render_folders();
        self.refresh_status();
    }

    /// Also follows the models being downloaded or removed above.
    fn refresh_status(&self) {
        let on = self.is_on();
        let models = (self.spec.models_installed)();
        self.toggle.set_sensitive(on || models);
        self.detail.set_visible(!on && !models);
        let status = self.spec.slot.status();
        let text = status_text(self.spec, &status);
        if self.status.text() != text {
            self.status.set_text(&text);
        }
        let label = tr(if status == ReaderStatus::Paused {
            "Resume"
        } else {
            "Pause"
        });
        if self.pause.label().as_deref() != Some(label.as_str()) {
            self.pause.set_label(&label);
        }
    }

    fn watch_status(self: &Rc<Self>) {
        if self.ticker.borrow().is_some() {
            return;
        }
        self.refresh_status();
        let row = Rc::downgrade(self);
        let ticker = glib::timeout_add_local(STATUS_REFRESH, move || match row.upgrade() {
            Some(row) => {
                row.refresh_status();
                glib::ControlFlow::Continue
            }
            None => glib::ControlFlow::Break,
        });
        self.ticker.replace(Some(ticker));
    }

    fn stop_watching(&self) {
        if let Some(ticker) = self.ticker.take() {
            ticker.remove();
        }
    }

    fn toggle_pause(self: &Rc<Self>) {
        if self.spec.slot.status() == ReaderStatus::Paused {
            self.spec.slot.resume();
        } else {
            self.spec.slot.pause();
        }
        self.refresh_status();
    }

    fn render_folders(self: &Rc<Self>) {
        while let Some(child) = self.folders.first_child() {
            self.folders.remove(&child);
        }
        let folders = (self.spec.folders)(&self.manager);
        if folders.is_empty() {
            let empty = description_label(self.spec.no_folders);
            empty.add_css_class("settings-exclusion-row");
            self.folders.append(&empty);
        }
        for folder in folders {
            self.folders.append(&self.folder_row(folder));
        }
    }

    fn folder_row(self: &Rc<Self>, folder: String) -> gtk::Box {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 9);
        row.add_css_class("settings-exclusion-row");
        row.append(&crate::assets::primary_icon(
            icons::FOLDER,
            crate::assets::CHROME_ICON_PX,
        ));
        let shown = super::general::abbreviate_home(Path::new(&folder));
        let name = gtk::Label::new(Some(&shown));
        name.set_xalign(0.0);
        name.set_hexpand(true);
        name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        row.append(&name);
        let remove = remove_button(&shown);
        let forget = self.weak(move |row| row.remove_folder(&folder));
        remove.connect_clicked(move |_| forget());
        row.append(&remove);
        row
    }

    pub(super) fn remove_folder(self: &Rc<Self>, folder: &str) {
        let mut folders = (self.spec.folders)(&self.manager);
        folders.retain(|candidate| candidate != folder);
        self.set_folders(folders);
    }

    fn set_folders(self: &Rc<Self>, folders: Vec<String>) {
        (self.spec.set_folders)(&self.manager, folders);
        self.spec.slot.apply(&self.manager);
        self.render_folders();
    }

    fn choose_folder(self: &Rc<Self>) {
        let Some(window) = self.toggle.root().and_downcast::<gtk::Window>() else {
            return;
        };
        let dialog = gtk::FileDialog::builder()
            .title(tr(self.spec.choose_folder))
            .modal(true)
            .build();
        let row = Rc::downgrade(self);
        dialog.select_folder(Some(&window), gio::Cancellable::NONE, move |result| {
            let (Ok(file), Some(row)) = (result, row.upgrade()) else {
                return;
            };
            // Settings are saved as text, so a folder whose name is not valid UTF-8 is left out.
            let Some(folder) = file
                .path()
                .and_then(|path| path.to_str().map(str::to_owned))
            else {
                return;
            };
            let mut folders = (row.spec.folders)(&row.manager);
            if !folders.contains(&folder) {
                folders.push(folder);
                row.set_folders(folders);
            }
        });
    }
}

pub(super) fn status_text(spec: &ReaderRowSpec, status: &ReaderStatus) -> String {
    match status {
        ReaderStatus::Off => String::new(),
        ReaderStatus::Starting => tr(spec.starting),
        ReaderStatus::Reading(progress) => (spec.reading)(progress),
        ReaderStatus::Done { items } => (spec.done)(*items),
        ReaderStatus::Paused => tr("Paused"),
        ReaderStatus::NeedsModels => tr(spec.needs_models),
        ReaderStatus::Unavailable(reason) => {
            rust_i18n::t!("Reading stopped: %{reason}", reason = reason).into_owned()
        }
    }
}

fn description_label(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(&tr(text)));
    label.add_css_class("settings-option-description");
    label.set_xalign(0.0);
    label.set_wrap(true);
    label
}

fn action_button(text: &str) -> gtk::Button {
    let button = gtk::Button::with_label(&tr(text));
    button.add_css_class("settings-action-button");
    button.set_valign(gtk::Align::Center);
    button
}

/// Icon-only, so it carries a tooltip and an accessible name.
fn remove_button(shown: &str) -> gtk::Button {
    let remove = gtk::Button::new();
    for class in [
        "settings-action-button",
        "settings-action-icon-button",
        "danger",
    ] {
        remove.add_css_class(class);
    }
    remove.set_valign(gtk::Align::Center);
    remove.set_tooltip_text(Some(&tr("Remove folder")));
    let icon = crate::assets::danger_icon(icons::TRASH, crate::assets::CHROME_ICON_PX);
    icon.set_halign(gtk::Align::Center);
    remove.set_child(Some(&icon));
    crate::ui::accessibility::set_label(
        &remove,
        &rust_i18n::t!("Remove folder %{folder}", folder = shown),
    );
    remove
}

#[cfg(test)]
mod tests;
