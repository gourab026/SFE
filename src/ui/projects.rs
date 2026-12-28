// SPDX-License-Identifier: MIT

//! Projects in the interface: the list every window shares, saving changes to
//! it, and the dialogs and page built on it.

use std::{
    cell::{Cell, RefCell},
    io,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

use gtk::{gio, glib, prelude::*};

use crate::{
    adapters::probes::{self, Presence},
    model::Location,
    services::{
        ListenerGuard, Listeners,
        projects::{self as service, Item, Project, Snapshot},
    },
    ui::modal::{ModalHost, show_error_dialog},
};

mod activity;
mod advice;
mod app_picker;
mod calendar;
mod chart;
mod choice_list;
mod command_dialog;
pub(in crate::ui) mod dialogs;
mod edit_dialog;
pub(crate) mod file_history;
mod git;
mod list_page;
mod look;
mod look_up;
mod page;
mod panel;
mod picker;
mod rule_dialog;
mod stage_dialog;
mod start;
mod suggestion;
mod tidy;
mod watcher;

pub(in crate::ui) use dialogs::{Close, present as present_dialog};
pub(crate) use edit_dialog::{Start, show_new};
pub(crate) use list_page::build as build_list_page;
pub(crate) use look::{icon_name_of, show_icon};
pub(crate) use page::{build as build_page, repository_state};
pub(crate) use picker::{Purpose, choose};
pub(crate) use start::start;
pub(crate) use suggestion::{has_rule_for, offer_rule};
pub(crate) use watcher::{
    setting_changed as rule_setting_changed, start as watch_rules, waiting_in,
};

/// How long a "done" notice stays up.
pub(crate) const NOTICE_TIME: Duration = Duration::from_secs(3);

type Changed = Rc<dyn Fn()>;
pub(crate) type Watch = ListenerGuard<Changed>;

#[derive(Default)]
struct Hub {
    projects: RefCell<Rc<Vec<Project>>>,
    revision: Cell<u64>,
    requested: Cell<bool>,
    listeners: Rc<Listeners<Changed>>,
}

thread_local! {
    static HUB: Hub = Hub::default();
}

pub(crate) fn all() -> Rc<Vec<Project>> {
    HUB.with(|hub| hub.projects.borrow().clone())
}

pub(crate) fn find(id: &str) -> Option<Project> {
    all().iter().find(|project| project.id == id).cloned()
}

/// The project whose page, or one of whose folders, `location` is in.
pub(crate) fn at(location: &Location) -> Option<String> {
    if let Some(id) = location.project_shown() {
        return Some(id.to_owned());
    }
    let path = location.native_path()?;
    all()
        .iter()
        .find(|project| project.contains(path))
        .map(|project| project.id.clone())
}

/// Reads the saved projects the first time any window asks for them.
pub(crate) fn load() {
    if HUB.with(|hub| hub.requested.replace(true)) {
        return;
    }
    glib::spawn_future_local(async {
        match service::load().await {
            Ok(snapshot) => adopt(snapshot),
            Err(error) => tracing::warn!(%error, "unable to read projects"),
        }
    });
}

/// Calls `listener` after every change until the returned guard is dropped.
pub(crate) fn connect_changed(listener: impl Fn() + 'static) -> Watch {
    HUB.with(|hub| hub.listeners.add(Rc::new(listener)))
}

fn notify_changed() {
    let listeners = HUB.with(|hub| hub.listeners.clone());
    listeners.notify(|listener| listener());
}

fn adopt(snapshot: Snapshot) {
    let listeners = HUB.with(|hub| {
        if snapshot.revision <= hub.revision.get() {
            return None;
        }
        hub.revision.set(snapshot.revision);
        hub.projects.replace(Rc::new(snapshot.projects));
        Some(hub.listeners.clone())
    });
    let Some(listeners) = listeners else {
        return;
    };
    let names = all()
        .iter()
        .map(|project| (project.id.clone(), project.name.clone()))
        .collect();
    crate::model::set_project_names(names);
    listeners.notify(|listener| listener());
}

/// Queues `edit` at once, so it is saved even when the window closes right after.
pub(crate) fn change(
    edit: impl FnOnce(&mut Vec<Project>) + Send + 'static,
) -> impl Future<Output = io::Result<()>> {
    let saving = service::change(edit);
    async move {
        adopt(saving.await?);
        Ok(())
    }
}

/// Saves `edit` for every window, telling the user when it could not be saved.
fn save(anchor: &impl IsA<gtk::Widget>, edit: impl FnOnce(&mut Vec<Project>) + Send + 'static) {
    let anchor = anchor.as_ref().downgrade();
    let saving = change(edit);
    glib::spawn_future_local(async move {
        if let Err(error) = saving.await {
            tracing::warn!(%error, "unable to save projects");
            if let Some(anchor) = anchor.upgrade() {
                report_failure(&anchor, &error);
            }
        }
    });
}

fn report_failure(anchor: &impl IsA<gtk::Widget>, error: &io::Error) {
    show_error_dialog(
        anchor,
        &crate::i18n::tr("Unable to save the project"),
        &error.to_string(),
    );
}

pub(crate) fn update(
    anchor: &impl IsA<gtk::Widget>,
    id: &str,
    edit: impl FnOnce(&mut Project) + Send + 'static,
) {
    let id = id.to_owned();
    save(anchor, move |projects| {
        if let Some(project) = projects.iter_mut().find(|project| project.id == id) {
            edit(project);
        }
    });
}

/// Adds items to a project, by reference.
fn add_items(anchor: &impl IsA<gtk::Widget>, id: &str, items: Vec<Item>) {
    if items.is_empty() {
        return;
    }
    update(anchor, id, move |project| {
        for item in items {
            project.add(item);
        }
    });
}

/// Adds dropped or picked files and folders, looking up which is which first.
pub(crate) fn add_locations(anchor: &impl IsA<gtk::Widget>, id: &str, locations: Vec<Location>) {
    let (anchor, id) = (anchor.as_ref().downgrade(), id.to_owned());
    glib::spawn_future_local(async move {
        let found = probes::presence(&locations, &gio::Cancellable::new()).await;
        let mut items = Vec::new();
        for (location, presence) in locations.iter().zip(found) {
            if let Presence::Present { folder } = presence {
                let folder = folder || links_to_folder(location).await;
                items.extend(Item::for_location(location, folder));
            }
        }
        if let Some(anchor) = anchor.upgrade() {
            add_with_notice(&anchor, &id, items);
        }
    });
}

async fn links_to_folder(location: &Location) -> bool {
    let Some(path) = location.native_path().map(Path::to_path_buf) else {
        return false;
    };
    gio::spawn_blocking(move || path.is_dir())
        .await
        .unwrap_or(false)
}

/// Adds `items` from outside the project's page and says what happened.
pub(crate) fn add_with_notice(anchor: &gtk::Widget, id: &str, items: Vec<Item>) {
    let (Some(project), Some(host)) = (find(id), ModalHost::for_widget(anchor)) else {
        return;
    };
    let notice = if items.is_empty() {
        crate::i18n::tr("These items cannot be added to a project")
    } else {
        rust_i18n::t!("Added to “%{name}”", name = project.name).into_owned()
    };
    add_items(anchor, id, items);
    crate::ui::notice::show_notice(&host.overlay, None, &notice, NOTICE_TIME);
}

pub(crate) fn show_edit(anchor: &impl IsA<gtk::Widget>, id: &str) {
    if let Some(project) = find(id) {
        edit_dialog::show_edit(anchor, &project);
    }
}

pub(crate) fn confirm_delete(anchor: &impl IsA<gtk::Widget>, id: &str) {
    if let Some(project) = find(id) {
        dialogs::confirm_delete(anchor, &project);
    }
}

/// Whether a custom action may be offered for `paths` in `folder`: one that
/// belongs to projects shows only inside them.
pub(crate) fn offers_action(id: &str, folder: &Path, paths: &[PathBuf]) -> bool {
    let projects = all();
    let offered = |path: &Path| !service::action_belongs_elsewhere(&projects, id, Some(path));
    offered(folder) || (!paths.is_empty() && paths.iter().all(|path| offered(path)))
}

/// The projects whose name contains `query`, for the search window.
pub(crate) fn matching(query: &str) -> Vec<Project> {
    let query = crate::services::fold_for_search(query.trim());
    if query.is_empty() {
        return Vec::new();
    }
    all()
        .iter()
        .filter(|project| crate::services::fold_for_search(&project.name).contains(&query))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests;
