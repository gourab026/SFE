// SPDX-License-Identifier: MIT

//! A desktop notification when a long operation ends, or any copy or move goes wrong, while SFE
//! is in the background.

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

/// What the notification of an ended task says; a `problem` replaces what the task was.
#[derive(Debug, Eq, PartialEq)]
struct Ending {
    title: &'static str,
    problem: Option<String>,
}

impl Ending {
    fn done(title: &'static str) -> Self {
        Self {
            title,
            problem: None,
        }
    }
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

    fn missing(&self, items: usize) -> String {
        let moving = self.heading == "Moving items";
        crate::i18n::count(
            if moving {
                "items_kept"
            } else {
                "items_not_copied"
            },
            items,
        )
    }

    fn ending(&self, event: &BrowserEvent) -> Option<Ending> {
        let title = match event {
            BrowserEvent::TransferCompleted { not_copied: 0 } => self.transfer_done(),
            BrowserEvent::TransferCompleted { not_copied } => {
                return self.transfer_done().map(|_| Ending {
                    title: "Completed with errors",
                    problem: Some(self.missing(*not_copied)),
                });
            }
            BrowserEvent::ArchiveCompleted { .. } => match self.heading.as_str() {
                "Compressing items" => Some("Compression complete"),
                "Processing archive…" => Some("Extraction complete"),
                _ => None,
            },
            BrowserEvent::DeletionFinished { succeeded: true } => {
                (self.heading == "Deleting items").then_some("Deletion complete")
            }
            BrowserEvent::OperationFailed { message, .. }
            | BrowserEvent::OperationCompletedWithErrors { message, .. } => {
                return Some(Ending {
                    title: "Unable to complete operation",
                    problem: Some(message.clone()),
                });
            }
            _ => None,
        };
        title.map(Ending::done)
    }
}

/// A copy or move with a problem, such as a full drive, is told however soon it came.
fn is_worth_telling(took: Duration, problem: bool, window_active: bool, enabled: bool) -> bool {
    enabled && !window_active && (problem || took >= LONG_OPERATION)
}

impl FileProgressState {
    /// Tells the desktop that the operation shown here ended, when nobody was watching it.
    pub(in crate::ui::browser) fn notify_ending(&self, event: &BrowserEvent) {
        let ending = self
            .running_task
            .borrow()
            .as_ref()
            .and_then(|task| task.ending(event));
        let Some(ending) = ending else {
            return;
        };
        let Some(task) = self.running_task.take() else {
            return;
        };
        if is_worth_telling(
            task.started.elapsed(),
            ending.problem.is_some() && task.transfer_done().is_some(),
            any_window_is_active(),
            PreferenceManager::shared().notify_when_finished(),
        ) {
            let body = ending.problem.unwrap_or_else(|| task.body());
            send(&tr(ending.title), &body, self.window_id());
        }
    }

    /// Tells the desktop that this window waits for an answer, however short it has run.
    pub(in crate::ui::browser) fn notify_question(&self, title: &str, body: &str) {
        let enabled = PreferenceManager::shared().notify_when_finished();
        if enabled && !any_window_is_active() {
            send(title, body, self.window_id());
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
