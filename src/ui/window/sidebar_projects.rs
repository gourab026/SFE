// SPDX-License-Identifier: MIT

//! The sidebar's Projects section: one row per project, opening its page,
//! below the one that lists them all.

use std::rc::Rc;

use gtk::{gdk, prelude::*};

use super::{
    SidebarState,
    sidebar::PlaceNavigation,
    sidebar_context_menu::sidebar_context_option,
    sidebar_popover::{context_popover, open_on_secondary_click},
    sidebar_rows::sidebar_button,
    sidebar_sections::{CollapsibleSection, SidebarSection},
};
use crate::{
    assets::icons,
    i18n::tr,
    model::Location,
    services::projects::Project,
    ui::{browser::locations_from_file_list_value, projects},
};

const PROJECTS_SHOWN: usize = 8;

/// What a row shows of its project; the sidebar is rebuilt when one changes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Shown([String; 5]);

impl From<&Project> for Shown {
    fn from(project: &Project) -> Self {
        Self([
            project.id.clone(),
            project.name.clone(),
            project.colour.clone(),
            project.icon.clone(),
            projects::waiting_in(&project.id).to_string(),
        ])
    }
}

/// The projects with a row of their own; the others are under "All projects".
fn newest(all: &[Project]) -> &[Project] {
    &all[all.len().saturating_sub(PROJECTS_SHOWN)..]
}

/// "Invoices (3)" while three files wait for the project's rules.
fn name_with_waiting(project: &Project) -> String {
    match projects::waiting_in(&project.id) {
        0 => project.name.clone(),
        waiting => format!("{} ({waiting})", project.name),
    }
}

impl SidebarState {
    pub(super) fn append_projects(self: &Rc<Self>) {
        if self.local_only {
            return;
        }
        let all = projects::all();
        self.projects_shown
            .replace(all.iter().map(Shown::from).collect());
        if all.is_empty() {
            return;
        }
        self.begin_section(SidebarSection::Projects);
        let header = self.append_section_header(SidebarSection::Projects);
        let collapsed = self.section_collapsed(SidebarSection::Projects);
        let (revealer, rows) = self.append_section_revealer(collapsed);
        let section = CollapsibleSection {
            header,
            revealer,
            rows,
        };
        let list = sidebar_button(icons::LIST, &tr("All projects"));
        self.bind_place_row(&list, Location::projects(), PlaceNavigation::Direct);
        self.append_sidebar_row(&list);
        for project in newest(&all) {
            self.append_project_row(project);
        }
        section.collect_rows(&self.widget);
        section.header.set_item_count(all.len());
        section.apply_state(collapsed, self.rail.get());
        self.projects_section.replace(Some(section));
    }

    fn append_project_row(self: &Rc<Self>, project: &Project) {
        let Some(location) = project.location() else {
            return;
        };
        let row = sidebar_button(icons::FOLDER, &name_with_waiting(project));
        if let Some(image) = row
            .child()
            .and_then(|content| content.first_child())
            .and_downcast::<gtk::Image>()
        {
            projects::show_icon(&image, project);
        }
        self.bind_place_row(&row, location, PlaceNavigation::Direct);
        self.accept_files(&row, &project.id);
        self.attach_project_menu(&row, &project.id);
        self.append_sidebar_row(&row);
    }

    /// Files and folders dropped on a project join it; nothing is moved.
    fn accept_files(&self, row: &gtk::Button, id: &str) {
        row.add_css_class("file-drop-zone");
        let drop = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
        drop.set_propagation_phase(gtk::PropagationPhase::Capture);
        let feedback = self.drop_feedback.clone();
        drop.connect_enter(move |target, _, _| {
            if let Some(row) = target.widget() {
                feedback.enter(&row);
                feedback.folder(&row, true);
            }
            gdk::DragAction::COPY
        });
        let feedback = self.drop_feedback.clone();
        drop.connect_leave(move |target| {
            if let Some(row) = target.widget() {
                feedback.leave(&row);
            }
        });
        let (view, id) = (self.view.downgrade(), id.to_owned());
        let feedback = self.drop_feedback.clone();
        drop.connect_drop(move |target, value, _, _| {
            if let Some(row) = target.widget() {
                feedback.leave(&row);
            }
            let (Some(view), Some(locations)) =
                (view.upgrade(), locations_from_file_list_value(value))
            else {
                return false;
            };
            projects::add_locations(&view.overlay(), &id, locations);
            true
        });
        row.add_controller(drop);
    }

    fn attach_project_menu(self: &Rc<Self>, row: &gtk::Button, id: &str) {
        let menu = crate::ui::accessibility::menu_box();
        menu.add_css_class("folder-context-menu");
        let open = sidebar_context_option(icons::APP_WINDOW, "Open project", false);
        let edit = sidebar_context_option(icons::PENCIL, "Edit…", false);
        let delete = sidebar_context_option(icons::TRASH, "Delete…", true);
        for option in [&open, &edit, &delete] {
            menu.append(option);
        }
        let popover = context_popover(row, &menu);
        let target = id.to_owned();
        self.connect_state_item(&open, &popover, move |state| {
            let _ = state
                .widget
                .activate_action("win.open-project", Some(&target.to_variant()));
        });
        let target = id.to_owned();
        self.connect_state_item(&edit, &popover, move |state| {
            projects::show_edit(&state.view.overlay(), &target);
        });
        let target = id.to_owned();
        self.connect_state_item(&delete, &popover, move |state| {
            projects::confirm_delete(&state.view.overlay(), &target);
        });
        open_on_secondary_click(row, &popover);
    }
}

pub(super) fn follow_changes(state: &Rc<SidebarState>) {
    projects::load();
    projects::watch_rules();
    let weak = Rc::downgrade(state);
    crate::ui::keep_until::follow(move || weak.upgrade().map(|state| state.view.clone()));
    let weak = Rc::downgrade(state);
    crate::ui::interrupted_copies::follow(move || weak.upgrade().map(|state| state.view.clone()));
    let weak = Rc::downgrade(state);
    crate::ui::backup::follow(move || weak.upgrade().map(|state| state.view.clone()));
    crate::ui::preferences::PreferenceManager::shared().bind_preference(
        &state.widget,
        crate::ui::preferences::PreferenceManager::watch_folder_rules,
        |_, _| projects::rule_setting_changed(),
    );
    let weak = Rc::downgrade(state);
    let watch = projects::connect_changed(move || {
        let Some(state) = weak.upgrade() else {
            return;
        };
        let now: Vec<_> = projects::all().iter().map(Shown::from).collect();
        if *state.projects_shown.borrow() != now {
            state.queue_rebuild();
        }
    });
    state.projects_watch.replace(Some(watch));
}
