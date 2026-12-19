// SPDX-License-Identifier: MIT
//! What an added integration still needs: its notice, its install button, and
//! noticing once it is there.

use std::{cell::RefCell, rc::Rc, time::Duration};

use gtk::{gio, glib, prelude::*};

use super::{Page, icon_label_button, icon_text_button, note};
use crate::{
    assets::icons,
    services::integration_catalog::{self, Entry, Requirement, RequirementResult, Setup},
    ui::{
        accessibility,
        settings::install_command::{launch_status, run_in_terminal, show_launch},
    },
};

pub(super) const OPENED_IN_TERMINAL: &str =
    "The installation opened in your terminal. This page updates when you return to it.";

const INSTALL_POLL: Duration = Duration::from_secs(3);
/// Ten minutes, for a large download on a slow connection.
const INSTALL_POLLS: u32 = 200;

fn incomplete(results: &[RequirementResult]) -> bool {
    results.iter().any(|result| !result.satisfied)
}

impl Page {
    /// The results of an entry that lacks a requirement; `None` while unchecked.
    pub(super) fn missing(&self, id: &str) -> Option<Vec<RequirementResult>> {
        self.requirements
            .borrow()
            .get(id)
            .filter(|results| incomplete(results))
            .cloned()
    }

    /// Looks again for whatever was missing, so an app installed meanwhile
    /// counts without selecting Refresh. Returns whether anything was missing.
    pub(super) fn recheck_missing(self: &Rc<Self>) -> bool {
        let entries: Vec<Entry> = (self.source.catalog)()
            .into_iter()
            .filter(|entry| self.missing(&entry.id).is_some())
            .collect();
        let missing = !entries.is_empty();
        if missing {
            self.check(entries);
        }
        missing
    }

    /// Called when an install starts: it can finish long after the user is back
    /// on this page, when no other event would recheck it.
    pub(super) fn install_watcher(self: &Rc<Self>) -> impl Fn() + use<> + 'static {
        let page = Rc::downgrade(self);
        move || {
            let Some(current) = page.upgrade() else {
                return;
            };
            let page = page.clone();
            let mut polls = 0;
            let source = glib::timeout_add_local(INSTALL_POLL, move || {
                let Some(page) = page.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                polls += 1;
                if page.recheck_missing() && polls < INSTALL_POLLS {
                    return glib::ControlFlow::Continue;
                }
                page.installing.take();
                glib::ControlFlow::Break
            });
            if let Some(previous) = current.installing.replace(Some(source)) {
                previous.remove();
            }
        }
    }

    /// Stores new results and redraws only for a difference, which keeps an open
    /// confirmation and the keyboard focus in place.
    pub(super) fn checked(self: &Rc<Self>, results: Vec<(String, Vec<RequirementResult>)>) {
        let mut changed = false;
        let mut completed = false;
        for (id, results) in results {
            let complete = !incomplete(&results);
            let previous = self.requirements.borrow_mut().insert(id, results.clone());
            changed |= previous.as_ref() != Some(&results);
            completed |= complete && previous.is_some_and(|previous| incomplete(&previous));
        }
        if completed {
            // A provider that stopped without its requirement needs a new start.
            (self.source.reload)();
        }
        if changed {
            self.rebuild();
        }
    }

    /// Names what is missing and offers to install it.
    pub(super) fn setup_notice(self: &Rc<Self>, entry: &Entry, name: &str) -> Option<gtk::Box> {
        let results = self.missing(&entry.id)?;
        let missing: Vec<String> = results
            .iter()
            .filter(|result| !result.satisfied)
            .map(|result| display_name(&result.requirement, name).to_owned())
            .collect();
        let single = missing.len() == 1;
        let missing = crate::i18n::list(missing);
        let notice = gtk::Box::new(gtk::Orientation::Vertical, 8);
        notice.add_css_class("integration-setup");
        notice.append(&note(&rust_i18n::t!(
            "Needs %{value} to work. Not installed on this computer yet.",
            value = missing
        )));
        let install = rust_i18n::t!("Install %{name}", name = missing);
        let status = launch_status();
        let reporting = status.clone();
        let button = match integration_catalog::missing_setup(&results, self.installers.get()) {
            Some(Setup::Command(command)) => {
                let button = if single {
                    icon_text_button(icons::DOWNLOADS, &install, false)
                } else {
                    icon_label_button(icons::DOWNLOADS, "Install", false)
                };
                accessibility::set_label(&button, &install);
                let started = self.install_watcher();
                button.connect_clicked(move |_| {
                    let opened = crate::i18n::tr(OPENED_IN_TERMINAL);
                    run_in_terminal(&command, &opened, &reporting);
                    started();
                });
                button
            }
            Some(Setup::Website(url)) => {
                let button = icon_label_button(icons::EXTERNAL_LINK, "Open download page", false);
                button.connect_clicked(move |button| open_website(button, &url, &reporting));
                button
            }
            None => return Some(notice),
        };
        button.set_halign(gtk::Align::Start);
        button.set_widget_name(&format!("integration-{}-setup", entry.id));
        notice.append(&button);
        notice.append(&status);
        Some(notice)
    }
}

fn open_website(button: &gtk::Button, url: &str, status: &gtk::Label) {
    let context = crate::ui::launch_context::for_display(&button.display());
    match gio::AppInfo::launch_default_for_uri(url, Some(&context)) {
        Ok(()) => status.set_visible(false),
        Err(error) => show_launch(status, Err(error.message())),
    }
}

/// The app's own name for a program named after it, such as `localsend` or
/// `kdeconnect-cli`, else the program or module name.
fn display_name<'a>(requirement: &'a Requirement, name: &'a str) -> &'a str {
    let plain = |text: &str| -> String {
        text.chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_lowercase())
            .collect()
    };
    let app = plain(name);
    let named_after_app = requirement.command.is_some()
        && !app.is_empty()
        && plain(requirement.label()).starts_with(&app);
    if named_after_app {
        name
    } else {
        requirement.label()
    }
}

/// Takes the place of the switch, which would claim the integration works.
pub(super) fn state(results: &[RequirementResult]) -> gtk::Label {
    let program = results
        .iter()
        .any(|result| !result.satisfied && result.requirement.command.is_some());
    let state = gtk::Label::new(Some(&crate::i18n::tr(if program {
        "App not installed"
    } else {
        "Missing"
    })));
    state.add_css_class("settings-option-description");
    state.add_css_class("integration-missing-state");
    state
}

/// Says which packages of a missing app count, where one exists in more forms
/// than the distribution's own.
pub(super) fn recognized_forms(name: &str, results: &[RequirementResult]) -> Option<gtk::Label> {
    results
        .iter()
        .any(|result| !result.satisfied && result.requirement.accepts_sandboxed())
        .then(|| {
            note(&rust_i18n::t!(
                "%{name} was not found as a system package, Flatpak or Snap. AppImage copies are not detected.",
                name = name
            ))
        })
}

/// Rechecks when the user comes back to the window, such as from the terminal.
pub(super) fn recheck_on_return(content: &gtk::Box, page: &Rc<Page>) {
    type Watched = Rc<RefCell<Option<(glib::WeakRef<gtk::Window>, glib::SignalHandlerId)>>>;
    fn stop(watched: &Watched) {
        if let Some((window, handler)) = watched.take()
            && let Some(window) = window.upgrade()
        {
            window.disconnect(handler);
        }
    }
    let watched = Watched::default();
    let watching = watched.clone();
    let page = Rc::downgrade(page);
    content.connect_map(move |content| {
        stop(&watching);
        let Some(window) = content.root().and_downcast::<gtk::Window>() else {
            return;
        };
        let page = page.clone();
        let handler = window.connect_is_active_notify(move |window| {
            if window.is_active()
                && let Some(page) = page.upgrade()
            {
                page.recheck_missing();
            }
        });
        watching.replace(Some((window.downgrade(), handler)));
    });
    content.connect_unmap(move |_| stop(&watched));
}
