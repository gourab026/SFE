// SPDX-License-Identifier: MIT

//! Opening a project in its own window, and keeping a window's tabs in one.

use std::{cell::RefCell, collections::HashMap, rc::Rc};

use gtk::{gio, glib, prelude::*};

use super::TabWindow;
use crate::{
    i18n::tr,
    model::Location,
    services::projects::{Item, Project},
    ui::{
        browser::paths::is_trash_location,
        notice::show_notice,
        projects::{self, Purpose, Start},
        tabs_session::{self, RestoredSession},
        window::launch::present_session,
    },
};

thread_local! {
    /// The window each project was opened in, so opening it again shows that one.
    static OPEN: RefCell<HashMap<String, glib::WeakRef<gtk::Window>>> = RefCell::default();
}

type ShortcutAction = fn(&Rc<TabWindow>);

impl TabWindow {
    pub(super) fn install_projects(self: &Rc<Self>, window: &gtk::ApplicationWindow) {
        self.install_project_action(window, "open-project", Self::open_project);
        self.install_project_action(window, "show-project-page", Self::show_project_page);
        self.install_project_action(window, "save-project-tabs", Self::save_project_tabs);
        self.install_project_shortcuts(window);
        let weak = Rc::downgrade(self);
        self.projects_watch
            .replace(Some(projects::connect_changed(move || {
                if let Some(state) = weak.upgrade() {
                    state.rename_project_tabs();
                }
            })));
    }

    fn install_project_action(
        self: &Rc<Self>,
        window: &gtk::ApplicationWindow,
        name: &str,
        run: fn(&Self, &str),
    ) {
        let action = gio::SimpleAction::new(name, Some(&String::static_variant_type()));
        let weak = Rc::downgrade(self);
        action.connect_activate(move |_, parameter| {
            let id = parameter.and_then(|value| value.get::<String>());
            if let (Some(state), Some(id)) = (weak.upgrade(), id) {
                run(&state, &id);
            }
        });
        window.add_action(&action);
    }

    /// The actions the project keyboard shortcuts run.
    fn install_project_shortcuts(self: &Rc<Self>, window: &gtk::ApplicationWindow) {
        let shortcuts: [(&str, ShortcutAction); 5] = [
            ("go-to-project", Self::go_to_project),
            ("new-project", Self::new_project),
            ("add-to-project", Self::add_to_project),
            ("save-tabs-as-project", Self::save_tabs_as_project),
            ("open-current-project", Self::open_current_project),
        ];
        for (name, run) in shortcuts {
            let action = gio::SimpleAction::new(name, None);
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, _| {
                if let Some(state) = weak.upgrade().filter(|state| !state.blocked()) {
                    run(&state);
                }
            });
            window.add_action(&action);
        }
    }

    /// Lets the user pick a project, or says there is none yet.
    fn pick_project(&self, purpose: &Purpose, chosen: impl Fn(&Project) + 'static) {
        let overlay = self.active_browser().overlay();
        if projects::all().is_empty() {
            let message = tr("There are no projects yet");
            show_notice(&overlay, None, &message, projects::NOTICE_TIME);
            return;
        }
        projects::choose(&overlay, purpose, chosen);
    }

    fn show_project_page(&self, id: &str) {
        if let Some(location) = projects::find(id).and_then(|project| project.location()) {
            self.active_browser().navigate_location(location);
        }
    }

    fn go_to_project(self: &Rc<Self>) {
        let view = self.active_browser().downgrade();
        let purpose = Purpose {
            title: "Go to a project",
            confirm: "Go",
        };
        self.pick_project(&purpose, move |project| {
            if let (Some(view), Some(location)) = (view.upgrade(), project.location()) {
                view.navigate_location(location);
            }
        });
    }

    fn new_project(self: &Rc<Self>) {
        projects::show_new(&self.active_browser(), Start::Empty, Vec::new());
    }

    fn save_tabs_as_project(self: &Rc<Self>) {
        projects::show_new(&self.active_browser(), Start::Tabs, Vec::new());
    }

    fn add_to_project(self: &Rc<Self>) {
        let view = self.active_browser();
        let overlay = view.overlay();
        let items: Vec<_> = view
            .command_targets()
            .iter()
            .filter(|entry| !is_trash_location(&entry.location))
            .filter_map(|entry| Item::for_location(&entry.location, entry.is_directory()))
            .collect();
        if items.is_empty() {
            let message = tr("Select the files or folders to add first");
            show_notice(&overlay, None, &message, projects::NOTICE_TIME);
            return;
        }
        let purpose = Purpose {
            title: "Add to project",
            confirm: "Add",
        };
        let anchor = overlay.downgrade();
        self.pick_project(&purpose, move |project| {
            if let Some(anchor) = anchor.upgrade() {
                projects::add_with_notice(anchor.upcast_ref(), &project.id, items.clone());
            }
        });
    }

    /// Opens the project shown, else the one holding the folder shown, else asks which.
    fn open_current_project(self: &Rc<Self>) {
        if let Some(id) = self.current_project() {
            self.open_project(&id);
            return;
        }
        let weak = Rc::downgrade(self);
        let purpose = Purpose {
            title: "Open a project",
            confirm: "Open",
        };
        self.pick_project(&purpose, move |project| {
            if let Some(state) = weak.upgrade() {
                state.open_project(&project.id);
            }
        });
    }

    fn current_project(&self) -> Option<String> {
        let location = self.active_browser().browser().active_location()?;
        if let Some(id) = location.project_id() {
            return Some(id.to_owned());
        }
        let path = location.native_path()?;
        projects::all()
            .iter()
            .find(|project| project.contains(path))
            .map(|project| project.id.clone())
    }

    fn open_project(&self, id: &str) {
        let Some(project) = projects::find(id) else {
            return;
        };
        if let Some(window) = open_window(id) {
            window.present();
            return;
        }
        let application = self
            .window
            .upgrade()
            .and_then(|window| window.application());
        let (Some(application), Some(session)) = (application, session_for(&project)) else {
            return;
        };
        let id = id.to_owned();
        let browser = present_session(&application, session, move |view| {
            projects::start(view, &project);
        });
        if let Some(window) = browser.overlay().root().and_downcast::<gtk::Window>() {
            OPEN.with_borrow_mut(|open| open.insert(id, window.downgrade()));
        }
    }

    /// Keeps the open tabs and split view in the project, without its own page.
    fn save_project_tabs(&self, id: &str) {
        let (mut locations, mut active, mut split) =
            self.open_locations(|location| location.project_id() != Some(id));
        if locations.is_empty() {
            (locations, active, split) = self.open_locations(|_| true);
        }
        let overlay = self.active_browser().overlay();
        let contents = tabs_session::session_contents(&locations, active, split)
            .ok()
            .filter(|contents| tabs_session::parse(contents).is_some());
        let Some(contents) = contents else {
            let message = tr("These tabs cannot be saved in a project");
            show_notice(&overlay, None, &message, projects::NOTICE_TIME);
            return;
        };
        projects::update(&overlay, id, move |project| project.tabs = Some(contents));
        show_notice(
            &overlay,
            None,
            &tr("Open tabs saved"),
            projects::NOTICE_TIME,
        );
    }

    fn rename_project_tabs(&self) {
        let shown: Vec<_> = self
            .tabs
            .borrow()
            .iter()
            .filter_map(|tab| Some((tab.id, tab.location()?, tab.content.browser.clone())))
            .filter(|(_, location, _)| location.project_id().is_some())
            .collect();
        for (id, location, browser) in shown {
            self.relabel(id, Some(&location));
            browser.refresh_page_name();
        }
    }
}

fn open_window(id: &str) -> Option<gtk::Window> {
    let window = OPEN.with_borrow(|open| open.get(id)?.upgrade());
    window.filter(gtk::Window::is_visible)
}

/// The saved tabs, else the project's folders, else its page.
pub(super) fn session_for(project: &Project) -> Option<RestoredSession> {
    if let Some(session) = project.tabs.as_deref().and_then(tabs_session::parse) {
        return Some(session);
    }
    let mut tabs: Vec<_> = project.folders().iter().map(Location::local).collect();
    if tabs.is_empty() {
        tabs.push(project.location()?);
    }
    tabs.truncate(tabs_session::MAX_RESTORED_TABS);
    Some(RestoredSession {
        tabs,
        active: 0,
        split: None,
    })
}

#[cfg(test)]
mod tests;
