// SPDX-License-Identifier: MIT

//! The first row of General: whether folders open in SFE, with one button to
//! make it so and one to give folders back to the app that had them.

use std::rc::Rc;

use gtk::{gio, glib, prelude::*};
use strata_desktop::portal_setup::folder_routes;

use crate::ui::preferences::PreferenceManager;

const FOLDER_TYPE: &str = strata_core::model::FOLDER_CONTENT_TYPE;

pub(super) fn sfe_desktop_id() -> String {
    format!("{}.desktop", strata_core::product::APPLICATION_ID)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum FolderDefault {
    Sfe,
    /// SFE is the folder app, but shortcuts or other apps still go elsewhere.
    Partly,
    /// Another app, by its name when the system knows one.
    Other(Option<String>),
    /// SFE runs from a build folder, so the system has no SFE app to pick.
    NotInstalled,
}

pub(super) fn classify(
    current: Option<(&str, String)>,
    sfe_installed: bool,
    routes_lead_to_sfe: bool,
) -> FolderDefault {
    match current {
        Some((id, _)) if id == sfe_desktop_id() && routes_lead_to_sfe => FolderDefault::Sfe,
        Some((id, _)) if id == sfe_desktop_id() => FolderDefault::Partly,
        _ if !sfe_installed => FolderDefault::NotInstalled,
        other => FolderDefault::Other(other.map(|(_, name)| name)),
    }
}

/// The row's description and button label, untranslated where fixed.
pub(super) fn wording(state: &FolderDefault) -> (String, &'static str) {
    match state {
        FolderDefault::Sfe => (crate::i18n::tr("SFE opens your folders."), "Undo"),
        FolderDefault::Partly => (
            crate::i18n::tr("Some shortcuts and apps still open folders in another file manager."),
            "Make SFE the default",
        ),
        FolderDefault::Other(Some(app)) => (
            rust_i18n::t!("Folders open in %{app}.", app = app).into_owned(),
            "Make SFE the default",
        ),
        FolderDefault::Other(None) => (
            crate::i18n::tr("Folders open in another app."),
            "Make SFE the default",
        ),
        FolderDefault::NotInstalled => (
            crate::i18n::tr("Install the SFE package to make it your default."),
            "Make SFE the default",
        ),
    }
}

fn read_state() -> FolderDefault {
    let current = gio::AppInfo::default_for_type(FOLDER_TYPE, false)
        .and_then(|app| Some((app.id()?.to_string(), app.display_name().to_string())));
    let installed = gio_unix::DesktopAppInfo::new(&sfe_desktop_id()).is_some();
    let routes_lead_to_sfe = folder_routes::lead_to_sfe().unwrap_or_else(|error| {
        tracing::warn!(%error, "could not read how this desktop opens folders");
        false
    });
    classify(
        current
            .as_ref()
            .map(|(id, name)| (id.as_str(), name.clone())),
        installed,
        routes_lead_to_sfe,
    )
}

fn make_default(manager: &PreferenceManager) -> Result<(), String> {
    let Some(sfe) = gio_unix::DesktopAppInfo::new(&sfe_desktop_id()) else {
        return Ok(());
    };
    let current = gio::AppInfo::default_for_type(FOLDER_TYPE, false)
        .and_then(|app| app.id())
        .map(|id| id.to_string());
    if current.as_deref() != Some(sfe_desktop_id().as_str()) {
        sfe.set_as_default_for_type(FOLDER_TYPE)
            .map_err(|error| error.to_string())?;
        manager.set_previous_folder_app(current);
    }
    folder_routes::take_over()
}

/// Hands folders back to the app that had them, or to the system's choice.
fn undo(manager: &PreferenceManager) -> Result<(), String> {
    let previous = manager
        .previous_folder_app()
        .and_then(|id| gio_unix::DesktopAppInfo::new(&id));
    match previous {
        Some(app) => app
            .set_as_default_for_type(FOLDER_TYPE)
            .map_err(|error| error.to_string())?,
        None => gio::AppInfo::reset_type_associations(FOLDER_TYPE),
    }
    manager.set_previous_folder_app(None);
    folder_routes::hand_back()
}

/// The description and button of the row, which follow the system's choice.
#[derive(Clone)]
struct DefaultAppRow {
    description: glib::WeakRef<gtk::Label>,
    button: glib::WeakRef<gtk::Button>,
}

impl DefaultAppRow {
    fn refresh(&self) {
        let state = read_state();
        let (text, action) = wording(&state);
        self.describe(&text);
        if let Some(button) = self.button.upgrade() {
            button.set_label(&crate::i18n::tr(action));
            button.set_sensitive(state != FolderDefault::NotInstalled);
        }
        if state == FolderDefault::Sfe {
            self.name_the_app_still_revealing_files(text);
        }
    }

    fn describe(&self, text: &str) {
        if let Some(description) = self.description.upgrade() {
            description.set_text(text);
        }
    }

    fn name_the_app_still_revealing_files(&self, shown: String) {
        let row = self.clone();
        glib::spawn_future_local(async move {
            let Some(app) = folder_routes::reveal_holder().await else {
                return;
            };
            let unchanged = row
                .description
                .upgrade()
                .is_some_and(|description| description.text() == shown);
            if unchanged {
                row.describe(&still_revealing(&app));
            }
        });
    }
}

fn still_revealing(app: &str) -> String {
    rust_i18n::t!(
        "SFE is the default. Desktop folders and “Show in folder” still open in %{app} while it runs in the background.",
        app = app
    )
    .into_owned()
}

pub(super) fn append_default_app(content: &gtk::Box, manager: &Rc<PreferenceManager>) {
    let button = gtk::Button::new();
    button.add_css_class("settings-action-button");
    button.set_valign(gtk::Align::Center);
    let row = super::control_row("Default file manager", " ", &button);
    content.append(&row);
    let description = row
        .first_child()
        .and_then(|copy| copy.last_child())
        .and_downcast::<gtk::Label>();
    let shown = DefaultAppRow {
        description: description
            .as_ref()
            .map(ObjectExt::downgrade)
            .unwrap_or_default(),
        button: button.downgrade(),
    };
    shown.refresh();
    let mapped = shown.clone();
    row.connect_map(move |_| mapped.refresh());
    let manager = manager.clone();
    button.connect_clicked(move |_| {
        let result = match read_state() {
            FolderDefault::Sfe => undo(&manager),
            _ => make_default(&manager),
        };
        shown.refresh();
        if let Err(error) = result {
            tracing::warn!(%error, "could not change the default file manager");
            shown.describe(&error);
        }
    });
}

#[cfg(test)]
mod tests;
