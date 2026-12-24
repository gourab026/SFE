// SPDX-License-Identifier: MIT

//! A project's page, shown in place of a listing at `project:///<id>`.

use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    rc::Rc,
    sync::{Arc, atomic::AtomicBool},
    time::Duration,
};

use gtk::{glib, prelude::*};

use super::{Watch, dialogs, edit_dialog, look};
use crate::{
    assets::icons,
    i18n::tr,
    services::{
        ActionCatalog,
        projects::{Project, WaitingFile},
    },
    ui::{
        accessibility,
        browser::{BrowserView, WeakBrowserView},
        controls::pane_header_action,
        security_scan::Panel,
        settings::WrapRow,
    },
};

mod automations;
mod items;
mod notes;
mod opening;
mod recent;
mod summary;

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
    icon: gtk::Image,
    title: gtk::Label,
    summary: summary::Section,
    security: Rc<Panel>,
    items: items::Section,
    opening: gtk::Box,
    notes: notes::Notes,
    tasks: gtk::Box,
    snippets: gtk::Box,
    recent: gtk::Box,
    actions: gtk::Box,
    rules: gtk::Box,
    /// Targets of items that are not where they were.
    missing: RefCell<HashSet<String>>,
    catalog: RefCell<Rc<ActionCatalog>>,
    /// Each rule's waiting files; `None` when its folder could not be read.
    waiting: RefCell<Vec<Option<Vec<WaitingFile>>>>,
    scan: RefCell<Arc<AtomicBool>>,
    ticks: Cell<u32>,
    ticking: Cell<bool>,
    watch: RefCell<Option<Watch>>,
}

pub(crate) fn build(view: &BrowserView, id: &str) -> gtk::Widget {
    super::load();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.add_css_class("overview-page");
    content.add_css_class("project-page");
    let scroll = gtk::ScrolledWindow::builder()
        .child(&content)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .hexpand(true)
        .vexpand(true)
        .build();
    accessibility::set_label(&scroll, &tr("Project"));
    let page = Page::new(view, id, &content);
    page.sync();
    // The widget keeps its page; everything inside refers back weakly.
    follow(&page, &scroll);
    scroll.upcast()
}

impl Page {
    fn new(view: &BrowserView, id: &str, content: &gtk::Box) -> Rc<Self> {
        let gone = gtk::Label::new(Some(&tr("This project is no longer here")));
        gone.add_css_class("project-hint");
        let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.append(&gone);
        content.append(&body);
        let page = Rc::new_cyclic(|weak: &std::rc::Weak<Self>| {
            let (icon, title) = append_header(&body, weak);
            let summary = summary::Section::new(&body);
            let security = Panel::new(&section, &body, view, id);
            let items = items::Section::new(&body, weak);
            let opening = section(&body, "When it opens");
            let notes = notes::Notes::new(&section(&body, "Notes"), weak);
            let tasks = notes::append_tasks(&body, weak);
            let snippets = notes::append_snippets(&body, weak);
            let recent = section(&body, "Recent files");
            let actions = automations::append_actions(&body, weak);
            let rules = automations::append_rules(&body, weak);
            Self {
                id: id.to_owned(),
                view: view.downgrade(),
                shown: RefCell::default(),
                body: body.clone(),
                gone,
                icon,
                title,
                summary,
                security,
                items,
                opening,
                notes,
                tasks,
                snippets,
                recent,
                actions,
                rules,
                missing: RefCell::default(),
                catalog: RefCell::new(crate::ui::actions::loaded_catalog()),
                waiting: RefCell::default(),
                scan: RefCell::default(),
                ticks: Cell::default(),
                ticking: Cell::default(),
                watch: RefCell::default(),
            }
        });
        let weak = Rc::downgrade(&page);
        page.watch.replace(Some(super::connect_changed(move || {
            if let Some(page) = weak.upgrade() {
                page.sync();
                automations::check_rules(&page);
            }
        })));
        page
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
        let before = self.shown.replace(Some(project.clone()));
        let changed = |same: fn(&Project, &Project) -> bool| {
            before.as_ref().is_none_or(|before| !same(before, &project))
        };
        if changed(|a, b| (&a.name, &a.colour, &a.icon) == (&b.name, &b.colour, &b.icon)) {
            look::show_icon(&self.icon, &project);
            self.title.set_text(&project.name);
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
        if changed(|a, b| a.rules == b.rules) {
            self.waiting.take();
            automations::show_rules(self, &project);
            automations::check_rules(self);
        }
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

fn append_header(body: &gtk::Box, page: &std::rc::Weak<Page>) -> (gtk::Image, gtk::Label) {
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    header.add_css_class("project-header");
    let icon = crate::assets::primary_icon(icons::FOLDER, 28);
    let title = gtk::Label::new(None);
    title.add_css_class("project-title");
    title.set_xalign(0.0);
    title.set_hexpand(true);
    title.set_ellipsize(gtk::pango::EllipsizeMode::End);
    header.append(&icon);
    header.append(&title);
    body.append(&header);
    let buttons = WrapRow::new(8);
    let open = text_button("Open project");
    open.add_css_class("primary");
    on_click(&open, page, |page, _| page.window_action("open-project"));
    let search = text_button("Search in project…");
    on_click(&search, page, |page, _| {
        page.window_action("search-project")
    });
    let edit = text_button("Edit…");
    on_click(&edit, page, |page, button| {
        if let Some(project) = page.project() {
            edit_dialog::show_edit(button, &project);
        }
    });
    let delete = text_button("Delete…");
    on_click(&delete, page, |page, button| {
        if let Some(project) = page.project() {
            dialogs::confirm_delete(button, &project);
        }
    });
    for button in [&open, &search, &edit, &delete] {
        buttons.append(button);
    }
    body.append(&buttons);
    (icon, title)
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

/// A heading with an empty box under it.
fn section(body: &gtk::Box, title: &str) -> gtk::Box {
    let heading = gtk::Label::new(Some(&tr(title)));
    heading.add_css_class("overview-heading");
    heading.set_xalign(0.0);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 4);
    body.append(&heading);
    body.append(&content);
    content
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

fn clear(content: &gtk::Box) {
    while let Some(child) = content.first_child() {
        content.remove(&child);
    }
}

fn row() -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    row.add_css_class("project-row");
    row
}

/// The wide part of a row: an icon, a name and a quieter second line.
fn row_button(icon: &impl IsA<gtk::Widget>, name: &str, detail: &str) -> gtk::Button {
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
    let button = gtk::Button::builder()
        .child(&content)
        .has_frame(false)
        .hexpand(true)
        .build();
    button.add_css_class("project-row-main");
    accessibility::set_label(&button, name);
    button
}

fn row_label(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    label.add_css_class(class);
    label.set_xalign(0.0);
    label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    label
}
