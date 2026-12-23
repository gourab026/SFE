// SPDX-License-Identifier: MIT

//! A desktop notification when a long operation ends while SFE is in the background.

use std::time::{Duration, Instant};

use gtk::{gio, glib, prelude::*};

use super::FileProgressState;
use crate::{app::BrowserEvent, i18n::tr, ui::preferences::PreferenceManager};

const LONG_OPERATION: Duration = Duration::from_secs(10);
const SHOW_WINDOW: &str = "show-window";
const SHOW_PROJECT: &str = "show-project";

/// What a notification says about the operation that is running.
#[derive(Clone)]
pub(super) struct RunningTask {
    started: Instant,
    heading: String,
    items: usize,
    destination: String,
}

impl RunningTask {
    pub(super) fn new(heading: &str, items: usize, destination: String) -> Self {
        Self {
            started: Instant::now(),
            heading: heading.to_owned(),
            items,
            destination,
        }
    }

    fn body(&self) -> String {
        let items = crate::i18n::count("items", self.items);
        if self.destination.is_empty() || self.transfer_done().is_none() {
            return items;
        }
        rust_i18n::t!(
            "%{items} to %{folder}",
            items = items,
            folder = self.destination
        )
        .into_owned()
    }

    fn transfer_done(&self) -> Option<&'static str> {
        match self.heading.as_str() {
            "Copying items" => Some("Copy complete"),
            "Moving items" => Some("Move complete"),
            _ => None,
        }
    }

    /// The notification title once `event` ends this task, if it does.
    fn ending(&self, event: &BrowserEvent) -> Option<&'static str> {
        match event {
            BrowserEvent::TransferCompleted => self.transfer_done(),
            BrowserEvent::ArchiveCompleted { .. } => match self.heading.as_str() {
                "Compressing items" => Some("Compression complete"),
                "Processing archive…" => Some("Extraction complete"),
                _ => None,
            },
            BrowserEvent::DeletionFinished { succeeded: true } => {
                (self.heading == "Deleting items").then_some("Deletion complete")
            }
            BrowserEvent::OperationFailed { .. }
            | BrowserEvent::OperationCompletedWithErrors { .. } => {
                Some("Unable to complete operation")
            }
            _ => None,
        }
    }
}

fn is_worth_telling(took: Duration, window_active: bool, enabled: bool) -> bool {
    enabled && !window_active && took >= LONG_OPERATION
}

impl FileProgressState {
    /// Tells the desktop that the operation shown here ended, when nobody was watching it.
    pub(in crate::ui::browser) fn notify_ending(&self, event: &BrowserEvent) {
        let title = self
            .running_task
            .borrow()
            .as_ref()
            .and_then(|task| task.ending(event));
        let (Some(title), Some(task)) = (title, title.and_then(|_| self.running_task.take()))
        else {
            return;
        };
        if is_worth_telling(
            task.started.elapsed(),
            any_window_is_active(),
            PreferenceManager::shared().notify_when_finished(),
        ) {
            send(&tr(title), &task.body(), self.window_id());
        }
    }

    fn window_id(&self) -> Option<u32> {
        let window = self.overlay.root()?;
        Some(window.downcast_ref::<gtk::ApplicationWindow>()?.id())
    }
}

/// Says that files wait for a project's folder rules, replacing what it said before.
/// Stays quiet while SFE is in use, where the sidebar shows the number.
pub(in crate::ui) fn files_waiting(project: &str, name: &str, files: usize) {
    if any_window_is_active() {
        return;
    }
    let Some(application) = gio::Application::default().and_downcast::<gtk::Application>() else {
        return;
    };
    offer_to_show_project(&application);
    let notification = notification(name, &crate::i18n::count("files_waiting", files));
    notification.set_default_action_and_target_value(
        &format!("app.{SHOW_PROJECT}"),
        Some(&project.to_variant()),
    );
    application.send_notification(Some(&format!("rules-{project}")), &notification);
}

fn offer_to_show_project(application: &gtk::Application) {
    if application.has_action(SHOW_PROJECT) {
        return;
    }
    let action = gio::SimpleAction::new(SHOW_PROJECT, Some(&String::static_variant_type()));
    let weak = application.downgrade();
    action.connect_activate(move |_, id| {
        let window = weak.upgrade().and_then(|application| {
            application
                .windows()
                .into_iter()
                .filter_map(|window| window.downcast::<gtk::ApplicationWindow>().ok())
                .find(|window| window.has_action("show-project-page"))
        });
        if let Some(window) = window {
            window.present();
            ActionGroupExt::activate_action(&window, "show-project-page", id);
        }
    });
    application.add_action(&action);
}

fn any_window_is_active() -> bool {
    gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|window| window.downcast::<gtk::Window>().ok())
        .any(|window| window.is_active())
}

fn notification(title: &str, body: &str) -> gio::Notification {
    let notification = gio::Notification::new(title);
    notification.set_body(Some(body));
    notification.set_icon(&gio::ThemedIcon::new(strata_core::product::APPLICATION_ID));
    notification
}

fn send(title: &str, body: &str, window: Option<u32>) {
    let Some(application) = gio::Application::default().and_downcast::<gtk::Application>() else {
        return;
    };
    let notification = notification(title, body);
    if let Some(window) = window {
        offer_to_show_window(&application);
        notification.set_default_action_and_target_value(
            &format!("app.{SHOW_WINDOW}"),
            Some(&window.to_variant()),
        );
    }
    application.send_notification(None, &notification);
}

fn offer_to_show_window(application: &gtk::Application) {
    if application.has_action(SHOW_WINDOW) {
        return;
    }
    let action = gio::SimpleAction::new(SHOW_WINDOW, Some(&u32::static_variant_type()));
    let weak = application.downgrade();
    action.connect_activate(move |_, id| {
        let window = weak
            .upgrade()
            .zip(id.and_then(glib::Variant::get::<u32>))
            .and_then(|(application, id)| application.window_by_id(id));
        if let Some(window) = window {
            window.present();
        }
    });
    application.add_action(&action);
}

#[cfg(test)]
mod tests;
