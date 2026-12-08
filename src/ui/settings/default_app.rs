// SPDX-License-Identifier: MIT

//! The first row of General: whether folders open in SFE, with one button to
//! make it so and one to give folders back to the app that had them.

use std::rc::Rc;

use gtk::{gio, glib, prelude::*};

use crate::ui::preferences::PreferenceManager;

const FOLDER_TYPE: &str = strata_core::model::FOLDER_CONTENT_TYPE;

pub(super) fn sfe_desktop_id() -> String {
    format!("{}.desktop", strata_core::product::APPLICATION_ID)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum FolderDefault {
    Sfe,
    /// Another app, by its name when the system knows one.
    Other(Option<String>),
    /// SFE runs from a build folder, so the system has no SFE app to pick.
    NotInstalled,
}

pub(super) fn classify(current: Option<(&str, String)>, sfe_installed: bool) -> FolderDefault {
    match current {
        Some((id, _)) if id == sfe_desktop_id() => FolderDefault::Sfe,
        _ if !sfe_installed => FolderDefault::NotInstalled,
        other => FolderDefault::Other(other.map(|(_, name)| name)),
    }
}

/// The row's description and button label, untranslated where fixed.
pub(super) fn wording(state: &FolderDefault) -> (String, &'static str) {
    match state {
        FolderDefault::Sfe => (crate::i18n::tr("SFE opens your folders."), "Undo"),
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
    classify(
        current
            .as_ref()
            .map(|(id, name)| (id.as_str(), name.clone())),
        installed,
    )
}

fn make_default(manager: &PreferenceManager) -> Result<(), glib::Error> {
    let Some(sfe) = gio_unix::DesktopAppInfo::new(&sfe_desktop_id()) else {
        return Ok(());
    };
    let previous = gio::AppInfo::default_for_type(FOLDER_TYPE, false)
        .and_then(|app| app.id())
        .map(|id| id.to_string())
        .filter(|id| *id != sfe_desktop_id());
    sfe.set_as_default_for_type(FOLDER_TYPE)?;
    manager.set_previous_folder_app(previous);
    Ok(())
}

/// Hands folders back to the app that had them, or to the system's choice.
fn undo(manager: &PreferenceManager) -> Result<(), glib::Error> {
    let previous = manager
        .previous_folder_app()
        .and_then(|id| gio_unix::DesktopAppInfo::new(&id));
    match previous {
        Some(app) => app.set_as_default_for_type(FOLDER_TYPE)?,
        None => gio::AppInfo::reset_type_associations(FOLDER_TYPE),
    }
    manager.set_previous_folder_app(None);
    Ok(())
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
    let show = {
        let button = button.downgrade();
        move |state: &FolderDefault| {
            let (text, action) = wording(state);
            if let Some(label) = &description {
                label.set_text(&text);
            }
            if let Some(button) = button.upgrade() {
                button.set_label(&crate::i18n::tr(action));
                button.set_sensitive(*state != FolderDefault::NotInstalled);
            }
        }
    };
    show(&read_state());
    let refresh = show.clone();
    row.connect_map(move |_| refresh(&read_state()));
    let manager = manager.clone();
    button.connect_clicked(move |_| {
        let result = match read_state() {
            FolderDefault::Sfe => undo(&manager),
            _ => make_default(&manager),
        };
        if let Err(error) = result {
            tracing::warn!(%error, "could not change the default file manager");
        }
        show(&read_state());
    });
}

#[cfg(test)]
mod tests;
