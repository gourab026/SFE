// SPDX-License-Identifier: MIT

//! Opening what belongs to a project: its apps, links, files, terminal and actions.

use gtk::{gio, glib, prelude::*};

use crate::{
    i18n::tr,
    model::Location,
    services::{
        InvocationSource,
        projects::{Item, ItemKind, Project},
    },
    ui::{
        actions,
        browser::{BrowserView, launch_terminal},
        modal::show_error_dialog,
    },
};

/// Opens everything ticked in the project, from its newly opened window.
pub(crate) fn start(view: &BrowserView, project: &Project) {
    for item in project.items.iter().filter(|item| item.open) {
        if item.kind != ItemKind::Folder {
            open_item(view, item);
        }
    }
    if project.terminal
        && let Some(folder) = project.folders().first()
    {
        launch_terminal(&Location::local(folder), &view.overlay());
    }
    for action in project.actions.iter().filter(|action| action.on_open) {
        run_action(view, project, &action.id);
    }
}

pub(super) fn open_item(view: &BrowserView, item: &Item) {
    match item.kind {
        ItemKind::Folder => {
            if let Some(location) = item.location() {
                view.navigate_location(location);
            }
        }
        ItemKind::File => {
            if let Some(location) = item.location() {
                view.browser().open_location(location);
            }
        }
        ItemKind::App => open_app(view, item),
        ItemKind::Link => open_link(view, item),
    }
}

fn open_app(view: &BrowserView, item: &Item) {
    let overlay = view.overlay();
    let context = crate::ui::launch_context::for_display(&overlay.display());
    let launched = gio_unix::DesktopAppInfo::new(&item.target)
        .ok_or_else(|| tr("This app is no longer installed"))
        .and_then(|app| {
            app.launch(&[], Some(&context))
                .map_err(|error| error.message().to_owned())
        });
    if let Err(detail) = launched {
        report(&overlay, item, &detail);
    }
}

fn open_link(view: &BrowserView, item: &Item) {
    let overlay = view.overlay();
    let context = crate::ui::launch_context::for_display(&overlay.display());
    let (weak, item) = (overlay.downgrade(), item.clone());
    glib::spawn_future_local(async move {
        let opened =
            gio::AppInfo::launch_default_for_uri_future(&item.target, Some(&context)).await;
        if let (Err(error), Some(overlay)) = (opened, weak.upgrade()) {
            report(&overlay, &item, error.message());
        }
    });
}

fn report(overlay: &gtk::Overlay, item: &Item, detail: &str) {
    let title = rust_i18n::t!("Unable to open “%{name}”", name = item.label());
    show_error_dialog(overlay, &title, detail);
}

/// Runs one of the project's actions on its first folder.
pub(super) fn run_action(view: &BrowserView, project: &Project, id: &str) {
    let overlay = view.overlay();
    let Some(folder) = project.folders().into_iter().next() else {
        show_error_dialog(
            &overlay,
            &tr("Unable to run action"),
            &tr("Add a folder to the project first"),
        );
        return;
    };
    let (weak, id) = (overlay.downgrade(), id.to_owned());
    let loading = actions::shared().reload();
    glib::spawn_future_local(async move {
        let catalog = loading.await;
        let Some(overlay) = weak.upgrade() else {
            return;
        };
        let action = catalog
            .actions()
            .iter()
            .find(|action| action.id() == id && action.definition.enabled)
            .cloned();
        match action {
            Some(action) => actions::run_action(
                &overlay,
                action,
                vec![folder.clone()],
                folder,
                InvocationSource::Background,
                None,
            ),
            None => show_error_dialog(
                &overlay,
                &tr("Unable to run action"),
                &tr("This action was deleted or turned off"),
            ),
        }
    });
}
