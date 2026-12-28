// SPDX-License-Identifier: MIT

//! A project's page, shown in place of a listing at `project:///<id>`.

use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    rc::Rc,
    sync::{Arc, atomic::AtomicBool},
    time::Duration,
};

use gtk::{glib, prelude::*};

use super::{
    Watch, activity,
    file_history::{self, Target},
    git::Git,
    panel::{Panel, column, panel_row},
};
use crate::{
    assets::icons,
    i18n::tr,
    services::{
        ActionCatalog,
        projects::{Project, Repository, WaitingFile},
    },
    ui::{
        accessibility,
        browser::{BrowserView, WeakBrowserView},
        controls::pane_header_action,
        paged::PagedList,
        preferences::PreferenceManager,
        security_scan::{self, Panel as SecurityPanel},
    },
};

mod automations;
mod changes;
mod day;
mod git_automations;
mod header;
mod items;
mod left_off;
mod menu;
mod notes;
mod opening;
mod recent;
mod stages;
mod stats;
mod summary;
mod tabs;
mod worth;

pub(super) use automations::rule_text;
pub(crate) use summary::repository_state;
#[cfg(test)]
pub(super) use {items::git_status, summary::shown_types};

const TICK: Duration = Duration::from_secs(1);
/// How often a missing item is looked for again while the page is shown.
const TICKS_BETWEEN_CHECKS: u32 = 3;

pub(super) struct Page {
    id: String,
    view: WeakBrowserView,
    shown: RefCell<Option<Project>>,
    body: gtk::Box,
    gone: gtk::Label,
    header: header::Header,
    tabs: tabs::Tabs,
    stages: gtk::Box,
    left_off: left_off::Section,
    worth: worth::Section,
    stats: stats::Stats,
    changes: changes::Section,
    notes: notes::Notes,
    tasks: notes::Tasks,
    snippets: Rc<PagedList>,
    items: items::Section,
    summary: summary::Section,
    git: Rc<Git>,
    git_automations: git_automations::Section,
    recent: gtk::Box,
    security: Rc<SecurityPanel>,
    opening: gtk::Box,
    actions: Rc<PagedList>,
    rules: Rc<PagedList>,
    /// Targets of items that are not where they were.
    missing: RefCell<BTreeSet<String>>,
    repositories: RefCell<Vec<Repository>>,
    catalog: RefCell<Rc<ActionCatalog>>,
    /// Each rule's waiting files; `None` when its folder could not be read.
    waiting: RefCell<Vec<Option<Vec<WaitingFile>>>>,
    scan: RefCell<Arc<AtomicBool>>,
    ticks: Cell<u32>,
    ticking: Cell<bool>,
    watches: RefCell<Vec<Watch>>,
}

pub(crate) fn build(view: &BrowserView, id: &str) -> gtk::Widget {
    super::load();
    activity::load();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.add_css_class("overview-page");
    content.add_css_class("project-page");
    let scroll = gtk::ScrolledWindow::builder()
        .child(&content)
        .hexpand(true)
        .vexpand(true)
        .build();
    accessibility::set_label(&scroll, &tr("Project"));
    let page = Page::new(view, id, &content);
    page.sync();
    // The widget keeps its page; everything inside refers back weakly.
    follow(&page, &scroll);
    let weak = Rc::downgrade(&page);
    PreferenceManager::shared().bind_preference(
        &scroll,
        PreferenceManager::git_in_projects,
        move |_, _| {
            if let Some(page) = weak.upgrade() {
                page.offer_git();
            }
        },
    );
    scroll.upcast()
}

impl Page {
    fn new(view: &BrowserView, id: &str, content: &gtk::Box) -> Rc<Self> {
        let gone = hint(&tr("This project is no longer here"));
        let body = column();
        content.append(&gone);
        content.append(&body);
        let page = Rc::new_cyclic(|weak: &std::rc::Weak<Self>| {
            let header = header::Header::new(&body, weak);
            let tabs = tabs::Tabs::new(&body, weak);
            let stages = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            tabs.home.append(&stages);
            let first = panel_row(&tabs.home);
            let left_off = left_off::Section::new(&first, weak);
            let worth = worth::Section::new(&first);
            let stats = stats::Stats::new(&tabs.home);
            let changes = changes::Section::new(&tabs.home, weak);
            let last = panel_row(&tabs.home);
            let tasks = notes::append_tasks(&last, weak);
            let (notes, snippets) = notes::append_notes(&last, weak);
            let items = items::Section::new(&tabs.files, &last, weak);
            let summary = summary::Section::new(&panel_row(&tabs.files));
            let git = Git::new(&view.downgrade());
            tabs.git.append(&git.widget);
            let recent = append_panel(&tabs.files, "Recent files");
            let security = SecurityPanel::new(
                |frame, title| Panel::of(frame, title).body,
                &tabs.files,
                view,
                id,
            );
            let opening = append_panel(&tabs.automations, "When it opens");
            let git_automations = git_automations::Section::new(&tabs.automations);
            let actions = automations::append_actions(&tabs.automations, weak);
            let rules = automations::append_rules(&tabs.automations, weak);
            Self {
                id: id.to_owned(),
                view: view.downgrade(),
                shown: RefCell::default(),
                body: body.clone(),
                gone,
                header,
                tabs,
                stages,
                left_off,
                worth,
                stats,
                changes,
                notes,
                tasks,
                snippets,
                items,
                summary,
                git,
                git_automations,
                recent,
                security,
                opening,
                actions,
                rules,
                missing: RefCell::default(),
                repositories: RefCell::default(),
                catalog: RefCell::new(crate::ui::actions::loaded_catalog()),
                waiting: RefCell::default(),
                scan: RefCell::default(),
                ticks: Cell::default(),
                ticking: Cell::default(),
                watches: RefCell::default(),
            }
        });
        page.follow_changes();
        page
    }

    fn follow_changes(self: &Rc<Self>) {
        let calling = |run: fn(&Rc<Self>)| {
            let weak = Rc::downgrade(self);
            move || {
                if let Some(page) = weak.upgrade() {
                    run(&page);
                }
            }
        };
        self.watches.replace(vec![
            super::connect_changed(calling(|page| {
                page.sync();
                automations::check_rules(page);
            })),
            activity::connect_changed(calling(|page| page.show_findings())),
            security_scan::connect_changed(calling(worth::show)),
        ]);
    }

    /// Shows what was found out about the project's folders.
    fn show_findings(self: &Rc<Self>) {
        stats::show(self);
        changes::show(self);
        worth::show(self);
    }

    fn offer_git(&self) {
        let repositories = self.repositories.borrow();
        let tops: Vec<_> = repositories
            .iter()
            .map(|repository| repository.top.clone())
            .collect();
        drop(repositories);
        let offered = PreferenceManager::shared().git_in_projects() && !tops.is_empty();
        self.tabs.offer_git(offered);
        self.git_automations.frame.set_visible(offered);
        self.git.set_repositories(tops);
        if offered {
            self.git.opened();
            let shows = file_history::take_for(&self.id).is_some_and(|target| match target {
                Target::History(file) => self.git.show_history_from_menu(&file),
                Target::Changes(top) => self.git.show_changes_in(&top),
            });
            if shows {
                self.tabs.show_git();
            }
        }
    }

    fn view(&self) -> Option<BrowserView> {
        self.view.upgrade()
    }

    fn project(&self) -> Option<Project> {
        self.shown.borrow().clone()
    }

    /// Shows the saved project, redrawing only the sections that changed.
    fn sync(self: &Rc<Self>) {
        let project = super::find(&self.id);
        self.body.set_visible(project.is_some());
        self.gone.set_visible(project.is_none());
        let Some(project) = project else {
            self.shown.take();
            return;
        };
        self.git.set_habits(project.git.clone());
        let before = self.shown.replace(Some(project.clone()));
        let changed = |same: fn(&Project, &Project) -> bool| {
            before.as_ref().is_none_or(|before| !same(before, &project))
        };
        if changed(|a, b| (&a.name, &a.colour, &a.icon) == (&b.name, &b.colour, &b.icon)) {
            self.header.show(&project);
        }
        if changed(|a, b| a.items == b.items) {
            items::show(self, &project);
            items::check(self);
            summary::refresh(self);
            self.security.refresh();
            recent::refresh(self);
        }
        if changed(|a, b| (&a.items, &a.tabs, a.terminal) == (&b.items, &b.tabs, b.terminal)) {
            opening::show(self, &project);
            self.left_off.show_plan(&project);
        }
        if changed(|a, b| (a.staged(), a.stage) == (b.staged(), b.stage)) {
            stages::show(self, &project);
        }
        self.notes.show(&project.notes);
        if changed(|a, b| a.tasks == b.tasks) {
            notes::show_tasks(self, &project);
        }
        if changed(|a, b| a.snippets == b.snippets) {
            notes::show_snippets(self, &project);
        }
        if changed(|a, b| a.actions == b.actions) {
            automations::show_actions(self, &project);
        }
        if changed(|a, b| a.git == b.git) {
            git_automations::show(self, &project);
        }
        if changed(|a, b| a.rules == b.rules) {
            self.waiting.take();
            automations::show_rules(self, &project);
            automations::check_rules(self);
        }
        self.show_findings();
    }

    /// Looks again at what can change outside SFE.
    fn refresh(self: &Rc<Self>) {
        items::check(self);
        summary::refresh(self);
        self.security.refresh();
        recent::refresh(self);
        automations::check_rules(self);
        automations::reload_actions(self);
    }

    fn edit(&self, edit: impl FnOnce(&mut Project) + Send + 'static) {
        if let Some(view) = self.view() {
            super::update(&view.overlay(), &self.id, edit);
        }
    }

    /// Saves a change the widgets already show, so they are not redrawn under the user.
    fn edit_in_place(&self, edit: impl Fn(&mut Project) + Send + 'static) {
        if let Some(project) = self.shown.borrow_mut().as_mut() {
            edit(project);
        }
        self.edit(edit);
    }

    fn start_ticking(self: &Rc<Self>, widget: &gtk::ScrolledWindow) {
        if self.ticking.replace(true) {
            return;
        }
        let (page, widget) = (Rc::downgrade(self), widget.downgrade());
        glib::timeout_add_local(TICK, move || {
            let Some(page) = page.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if !widget.upgrade().is_some_and(|widget| widget.is_mapped()) {
                page.ticking.set(false);
                return glib::ControlFlow::Break;
            }
            page.tick();
            glib::ControlFlow::Continue
        });
    }

    fn tick(self: &Rc<Self>) {
        self.items.show_git_status();
        self.ticks.set(self.ticks.get().wrapping_add(1));
        let due = self.ticks.get().is_multiple_of(TICKS_BETWEEN_CHECKS);
        if due && !self.missing.borrow().is_empty() {
            items::check(self);
        }
    }
}

impl Drop for Page {
    fn drop(&mut self) {
        self.scan
            .borrow()
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

fn follow(page: &Rc<Page>, scroll: &gtk::ScrolledWindow) {
    let shown = page.clone();
    scroll.connect_map(move |scroll| {
        shown.refresh();
        shown.start_ticking(scroll);
    });
    let hidden = Rc::downgrade(page);
    scroll.connect_unmap(move |_| {
        if let Some(page) = hidden.upgrade() {
            page.notes.save(&page);
            page.summary.pause();
            page.security.pause();
        }
    });
    let weak = Rc::downgrade(page);
    scroll.connect_state_flags_changed(move |scroll, before| {
        let returned = before.contains(gtk::StateFlags::BACKDROP)
            && !scroll.state_flags().contains(gtk::StateFlags::BACKDROP);
        if returned && let Some(page) = weak.upgrade() {
            page.refresh();
        }
    });
}

impl Page {
    /// Runs one of the window's project actions on this project.
    fn window_action(&self, name: &str) {
        if let Some(view) = self.view() {
            let _ = view
                .widget()
                .activate_action(&format!("win.{name}"), Some(&self.id.to_variant()));
        }
    }
}

fn append_panel(parent: &gtk::Box, title: &str) -> gtk::Box {
    let panel = Panel::new(title);
    parent.append(&panel.frame);
    panel.body
}

fn text_button(label: &str) -> gtk::Button {
    let button = gtk::Button::with_label(&tr(label));
    button.add_css_class("settings-action-button");
    button.set_valign(gtk::Align::Center);
    button
}

fn remove_button(label: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .child(&crate::assets::primary_icon(icons::X, 14))
        .has_frame(false)
        .build();
    pane_header_action(&button);
    accessibility::set_tooltip_and_label(&button, &tr(label));
    button
}

fn hint(text: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class("project-hint");
    label.set_xalign(0.0);
    label.set_wrap(true);
    label
}

fn on_click(
    button: &gtk::Button,
    page: &std::rc::Weak<Page>,
    run: impl Fn(&Rc<Page>, &gtk::Button) + 'static,
) {
    let page = page.clone();
    button.connect_clicked(move |button| {
        if let Some(page) = page.upgrade() {
            run(&page, button);
        }
    });
}

fn row() -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    row.add_css_class("project-row");
    row
}

/// The wide part of a row: an icon, a name and a quieter second line.
fn row_button(icon: &impl IsA<gtk::Widget>, name: &str, detail: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .child(&row_content(icon, name, detail))
        .has_frame(false)
        .hexpand(true)
        .build();
    button.add_css_class("project-row-main");
    accessibility::set_label(&button, name);
    button
}

fn row_content(icon: &impl IsA<gtk::Widget>, name: &str, detail: &str) -> gtk::Box {
    let labels = gtk::Box::new(gtk::Orientation::Vertical, 0);
    labels.set_hexpand(true);
    labels.set_valign(gtk::Align::Center);
    labels.append(&row_label(name, "project-row-name"));
    if !detail.is_empty() {
        labels.append(&row_label(detail, "project-row-detail"));
    }
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    content.append(icon);
    content.append(&labels);
    content
}

fn row_label(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class(class);
    label.set_xalign(0.0);
    label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    label
}
