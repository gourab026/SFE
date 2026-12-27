// SPDX-License-Identifier: MIT

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gtk::{gio, glib, prelude::*};

use crate::{
    adapters::location_for_file,
    app::{Browser, Presence},
    model::Location,
    ui::{
        blur::BlurBin,
        browser::BrowserView,
        close_guard::{
            Asked, CloseBlocker, Stoppable, finish_operations_before_exit, operations_active,
        },
        keys::{self, KeyPress, bindings::*},
        preferences::PreferenceManager,
        tabs_session,
    },
};

use super::{WindowContent, layout, tenxer_splash};

mod edges;
mod layout_choice;
mod pane_transfer;
mod panes;
mod projects;
mod quick;
mod snap;
mod split;
mod strip;
use strip::TabStrip;

#[cfg(test)]
mod tests;

struct ClosedTab {
    location: Location,
    index: usize,
}

struct Tab {
    id: u64,
    content: Rc<WindowContent>,
    focus: RefCell<Option<glib::WeakRef<gtk::Widget>>>,
    checking: RefCell<Option<Location>>,
    folder: RefCell<Option<String>>,
}

impl Tab {
    fn location(&self) -> Option<Location> {
        self.content
            .browser
            .browser()
            .active_location()
            .or_else(|| self.checking.borrow().clone())
    }
}

pub(in crate::ui::window) struct TabWindow {
    window: glib::WeakRef<gtk::ApplicationWindow>,
    preferences: Rc<PreferenceManager>,
    stack: gtk::Stack,
    edges: edges::EdgeDrop,
    /// Holds the active pane's row of tools while the view is split.
    shared_row: gtk::Box,
    drag_token: String,
    strip: TabStrip,
    tabs: RefCell<Vec<Rc<Tab>>>,
    closed_tabs: RefCell<Vec<ClosedTab>>,
    active: Cell<u64>,
    next_id: Cell<u64>,
    hints: Cell<bool>,
    presence: Cell<(Presence, bool)>,
    restoring: Cell<bool>,
    persist: bool,
    split: RefCell<Option<split::Split>>,
    /// A moved divider is waiting to be saved with the session.
    divider_save: Cell<bool>,
    projects_watch: RefCell<Option<crate::ui::projects::Watch>>,
    shelf: RefCell<Option<Rc<crate::ui::shelf::Bar>>>,
}

impl TabWindow {
    pub(in crate::ui::window) fn new(
        window: &gtk::ApplicationWindow,
        preferences: &Rc<PreferenceManager>,
        persist: bool,
    ) -> Rc<Self> {
        crate::ui::decoration::claim_titlebar(window);
        let stack = gtk::Stack::new();
        stack.set_hhomogeneous(false);
        stack.set_vhomogeneous(false);
        stack.set_vexpand(true);
        stack.set_transition_type(gtk::StackTransitionType::None);
        let strip = TabStrip::new();
        let shell = gtk::Box::new(gtk::Orientation::Vertical, 0);
        shell.append(strip.widget());
        let shared_row = gtk::Box::new(gtk::Orientation::Vertical, 0);
        shell.append(&shared_row);
        let edges = edges::EdgeDrop::around(&stack);
        shell.append(edges.widget());
        let overlay = gtk::Overlay::new();
        overlay.add_css_class("tab-window");
        overlay.set_child(Some(&BlurBin::new(&shell)));
        window.set_child(Some(&overlay));
        let state = Rc::new(Self {
            window: window.downgrade(),
            preferences: preferences.clone(),
            stack,
            edges,
            shared_row,
            strip,
            tabs: RefCell::new(Vec::new()),
            closed_tabs: RefCell::new(Vec::new()),
            active: Cell::new(0),
            next_id: Cell::new(1),
            hints: Cell::new(false),
            presence: Cell::new((Presence::default(), false)),
            restoring: Cell::new(false),
            persist,
            split: RefCell::new(None),
            divider_save: Cell::new(false),
            projects_watch: RefCell::new(None),
            shelf: RefCell::default(),
            drag_token: glib::uuid_string_random().to_string(),
        });
        state.strip.install_drop(&state);
        state.install_snap();
        state.install_edge_drop();
        state.guard_shared_row();
        state.install_shelf(&shell);
        state.add(None);
        state.install_actions(window);
        state.install_projects(window);
        state.install_keys(window);
        super::super::install_modal_focus_trap(window);
        keys::install_native_aliases(window);
        let weak = Rc::downgrade(&state);
        crate::ui::modal::set_modal_focus_fallback(
            window.upcast_ref(),
            Rc::new(move || {
                let browser = weak.upgrade().and_then(|state| {
                    let active = state.active.get();
                    state
                        .tabs
                        .borrow()
                        .iter()
                        .find(|tab| tab.id == active)
                        .map(|tab| tab.content.browser.clone())
                });
                if let Some(browser) = browser {
                    browser.restore_listing_focus();
                }
            }),
        );
        tenxer_splash::install(window, &overlay, preferences);
        preferences.register_save_notice_window(window.upcast_ref());
        let weak = Rc::downgrade(&state);
        crate::ui::close_guard::install(window, move |_| {
            let state = weak.upgrade()?;
            let browsers = state
                .tabs
                .borrow()
                .iter()
                .map(|tab| tab.content.browser.browser())
                .collect();
            running_operations(browsers)
        });
        let retained = state.clone();
        window.connect_unrealize(move |window| {
            PreferenceManager::shared().release_bindings_within(window);
            retained.leave_split();
            for tab in retained.tabs.take() {
                retained.stack.remove(&tab.content.overlay);
                tab.content.destroy();
            }
            finish_operations_before_exit();
            for name in [
                "search",
                "search-text",
                "quick-menu",
                "settings-at",
                "next-tab",
                "split-view",
                "split-direction",
                "split-copy",
                "split-move",
                "jump-folder",
                "refresh",
                "open-terminal",
                "toggle-arrow-scope",
                "new-tab",
                "close-tab",
                "reopen-tab",
                "previous-tab",
                "select-tab",
                "open-tab-at",
                "open-window-at",
                "sidebar-tab-drag",
                "open-project",
                "save-project-tabs",
                "search-project",
                "go-to-project",
                "new-project",
                "add-to-project",
                "save-tabs-as-project",
                "open-current-project",
            ] {
                window.remove_action(name);
            }
        });
        let weak = Rc::downgrade(&state);
        window.connect_is_active_notify(move |window| {
            if !window.is_active()
                && let Some(state) = weak.upgrade()
            {
                state.show_hints(false);
            }
        });
        let weak = Rc::downgrade(&state);
        crate::ui::presence::follow(window, move |presence, power_saver| {
            if let Some(state) = weak.upgrade() {
                state.set_presence(presence, power_saver);
            }
        });
        state
    }

    fn set_presence(&self, presence: Presence, power_saver: bool) {
        self.presence.set((presence, power_saver));
        self.share_presence();
    }

    fn share_presence(&self) {
        let (presence, power_saver) = self.presence.get();
        let browsers: Vec<_> = self
            .tabs
            .borrow()
            .iter()
            .map(|tab| {
                let shown = tab.id == self.active.get() || self.split_contains(tab.id);
                (shown, tab.content.browser.clone())
            })
            .collect();
        for (active, browser) in browsers {
            let presence = if active { presence } else { Presence::Hidden };
            browser.set_presence(presence, power_saver);
        }
    }

    fn active_tab(&self) -> Rc<Tab> {
        self.tabs
            .borrow()
            .iter()
            .find(|tab| tab.id == self.active.get())
            .expect("a window always has an active tab")
            .clone()
    }

    pub(in crate::ui::window) fn active_browser(&self) -> BrowserView {
        self.active_tab().content.browser.clone()
    }

    fn blocked(&self) -> bool {
        self.window
            .upgrade()
            .is_none_or(|window| super::super::visible_modal_layer(&window).is_some())
    }

    fn new_tab(self: &Rc<Self>) {
        if self.blocked() {
            return;
        }
        match self.active_browser().browser().active_location() {
            Some(location) => self.add(Some(location)),
            None => {
                self.add(None);
                super::super::open_default_folder(
                    &self.active_browser().browser(),
                    &self.preferences,
                );
            }
        }
    }

    fn reopen_closed_tab(self: &Rc<Self>) {
        if self.blocked() {
            return;
        }
        let closed = self.closed_tabs.borrow_mut().pop();
        let Some(closed) = closed else {
            return;
        };
        self.open_in_new_tab(closed.location);
        let target = self.tabs.borrow().get(closed.index).map(|tab| tab.id);
        if let Some(target) = target {
            self.reorder(self.active.get(), target);
        }
    }

    fn open_in_new_tab(self: &Rc<Self>, location: Location) {
        if self.blocked() || self.window.upgrade().is_none() {
            return;
        }
        tracing::debug!(location = %location.diagnostic_path(), "opening location in new tab");
        self.add(None);
        self.await_location(&self.active_tab(), location.clone());
        super::super::open_argument::route_location(self.active_browser(), location);
    }

    fn open_in_new_window(self: &Rc<Self>, location: Location) -> Option<BrowserView> {
        let application = self.window.upgrade()?.application()?;
        tracing::debug!(location = %location.diagnostic_path(), "opening location in new window");
        Some(super::super::open_argument::present_location_window(
            &application,
            location,
        ))
    }

    fn add(self: &Rc<Self>, location: Option<Location>) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let id = self.next_id.get();
        self.next_id.set(id + 1);
        let content = Rc::new(WindowContent::new(&window, &self.preferences));
        content.bind_context(&window, &self.preferences);
        let tab = Rc::new(Tab {
            id,
            content: content.clone(),
            focus: RefCell::new(None),
            checking: RefCell::new(None),
            folder: RefCell::new(None),
        });
        self.stack
            .add_named(&content.overlay, Some(&id.to_string()));
        let weak = Rc::downgrade(self);
        content.header.new_tab.connect_clicked(move |_| {
            if let Some(state) = weak.upgrade() {
                state.new_tab();
            }
        });
        let weak = Rc::downgrade(self);
        let more = content.header.more.downgrade();
        content.header.split.connect_clicked(move |_| {
            let (weak, more) = (weak.clone(), more.clone());
            // The More menu closes first and gives the focus back.
            glib::idle_add_local_once(move || {
                if let (Some(state), Some(more)) = (weak.upgrade(), more.upgrade()) {
                    state.open_layout_menu(more.upcast_ref());
                }
            });
        });
        self.link_panes(id, &content.browser);
        self.tabs.borrow_mut().push(tab);
        self.strip.add(self, id, &content.browser);
        for target in [
            content.header.new_tab.upcast_ref::<gtk::Widget>(),
            content.header.new.upcast_ref(),
        ] {
            strip::install_new_tab_drop(self, target);
        }
        content.header.pane_name.set_text(&tab_label(None));
        let weak = Rc::downgrade(self);
        content.browser.observe_tab_location(move |location| {
            if let Some(state) = weak.upgrade() {
                state.relabel(id, location);
                state.persist_session();
            }
        });
        if id == 1 {
            super::super::schedule_after_first_paint(&window, &content.sidebar, &self.preferences);
        } else {
            content.sidebar.schedule_after_first_paint(&content.overlay);
        }
        self.select(id);
        self.share_presence();
        self.refresh_chrome();
        if let Some(location) = location {
            content.browser.navigate_location(location);
        }
    }

    fn select(&self, id: u64) {
        if self.active.get() == id || self.blocked() {
            return;
        }
        if !self.split_contains(id) && self.split.borrow().is_some() {
            self.leave_split();
            self.persist_session();
        }
        self.select_pane(id);
    }

    /// Makes `id` the active tab; a split half stays where it is.
    fn select_pane(&self, id: u64) {
        if self.active.get() == id || self.blocked() {
            return;
        }
        let Some(tab) = self.tabs.borrow().iter().find(|tab| tab.id == id).cloned() else {
            return;
        };
        let Some(window) = self.window.upgrade() else {
            return;
        };
        if self.active.get() != 0 {
            let previous = self.active_tab();
            // Drop focus on the strip, header or footer: a click focuses a tab
            // button before `clicked` runs, and a restored tab is left before
            // its listing loads, with GTK's default focus on the footer.
            let content = &previous.content;
            let panes = [
                content.browser.widget(),
                content.sidebar.widget.clone(),
                content.preview.widget(),
            ];
            *previous.focus.borrow_mut() = gtk::prelude::RootExt::focus(&window)
                .filter(|widget| panes.iter().any(|pane| widget.is_ancestor(pane)))
                .map(|widget| widget.downgrade());
            previous.content.footer.shortcuts.cancel_chord();
            previous.content.browser.cancel_location_edit();
        }
        self.active.set(id);
        self.share_presence();
        if self.split_contains(id) {
            self.mark_split_panes();
        } else {
            self.stack.set_visible_child(&tab.content.overlay);
        }
        tab.content.activate_actions(&window);
        self.refresh_chrome();
        self.strip.select(id);
        self.refresh_title();
        let saved = tab
            .focus
            .borrow()
            .as_ref()
            .and_then(glib::WeakRef::upgrade)
            .filter(|widget| widget.is_mapped());
        // Saved focus may be a pane surface that is no longer focusable.
        if !saved.is_some_and(|focus| focus.grab_focus()) {
            tab.content.browser.browser().focus_active();
        }
        self.persist_session();
    }

    fn close(self: &Rc<Self>, id: u64) {
        if self.blocked() {
            return;
        }
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let tabs = self.tabs.borrow();
        let Some(index) = tabs.iter().position(|tab| tab.id == id) else {
            return;
        };
        let browser = tabs[index].content.browser.browser();
        if let Some(running) = running_operations(vec![browser]) {
            let weak = Rc::downgrade(self);
            running.show(window.upcast_ref(), &Asked::default(), move || {
                if let Some(state) = weak.upgrade() {
                    state.close(id);
                }
            });
            return;
        }
        if tabs.len() == 1 {
            drop(tabs);
            window.close();
            return;
        }
        if let Some(location) = tabs[index].location() {
            let mut closed = self.closed_tabs.borrow_mut();
            if closed.len() == 20 {
                closed.remove(0);
            }
            closed.push(ClosedTab { location, index });
        }
        drop(tabs);
        self.discard(id);
    }

    fn discard(self: &Rc<Self>, id: u64) {
        let tabs = self.tabs.borrow();
        let Some(index) = tabs.iter().position(|tab| tab.id == id) else {
            return;
        };
        let tab = tabs[index].clone();
        let next = tabs[if index + 1 < tabs.len() {
            index + 1
        } else {
            index - 1
        }]
        .id;
        drop(tabs);
        let remaining = self.drop_pane(id);
        if self.active.get() == id {
            self.select(remaining.as_ref().map_or(next, |panes| panes.next));
        }
        self.tabs.borrow_mut().retain(|tab| tab.id != id);
        self.stack.remove(&tab.content.overlay);
        tab.content.destroy();
        self.strip.remove(id);
        self.refresh_chrome();
        if let Some(remaining) = remaining {
            self.show_panes(remaining.layout, &remaining.panes);
        }
        self.persist_session();
    }

    /// Names a tab after its folder, or while it has none, after the location it is
    /// waiting on or failed to open, as its pane does. A folder ends the wait.
    fn relabel(&self, id: u64, location: Option<&Location>) {
        let awaited = self
            .tabs
            .borrow()
            .iter()
            .find(|tab| tab.id == id)
            .and_then(|tab| match location {
                Some(_) => {
                    tab.checking.take();
                    None
                }
                None => tab.checking.borrow().clone(),
            });
        let shown = location.or(awaited.as_ref());
        let label = tab_label(shown);
        self.strip.label(id, &label);
        if let Some(tab) = self.tabs.borrow().iter().find(|tab| tab.id == id) {
            tab.content.header.pane_name.set_text(&label);
        }
        self.set_folder(id, shown.map(|_| label));
    }

    fn await_location(&self, tab: &Tab, location: Location) {
        tab.checking.replace(Some(location));
        if tab.content.browser.browser().active_location().is_none() {
            self.relabel(tab.id, None);
        }
    }

    fn set_folder(&self, id: u64, folder: Option<String>) {
        let Some(tab) = self.tabs.borrow().iter().find(|tab| tab.id == id).cloned() else {
            return;
        };
        tab.folder.replace(folder);
        if id == self.active.get() {
            self.refresh_title();
        }
    }

    fn refresh_title(&self) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let title = self
            .tabs
            .borrow()
            .iter()
            .find(|tab| tab.id == self.active.get())
            .and_then(|tab| tab.folder.borrow().clone())
            .map_or_else(
                || strata_core::product::DISPLAY_NAME.to_owned(),
                |folder| format!("{folder} — {}", strata_core::product::DISPLAY_NAME),
            );
        window.set_title(Some(&title));
    }

    fn refresh_chrome(&self) {
        let multiple = self.tabs.borrow().len() > 1;
        self.strip.refresh_visibility();
        for tab in self.tabs.borrow().iter() {
            let header = &tab.content.header;
            if let Some(parent) = header.new_tab.parent().and_downcast::<gtk::Box>() {
                parent.remove(&header.new_tab);
            }
            for control in [&header.minimize, &header.maximize, &header.close] {
                if let Some(parent) = control.parent().and_downcast::<gtk::Box>() {
                    parent.remove(control);
                }
            }
            let active = tab.id == self.active.get();
            // With tabs, minimize, maximize and close sit together at the end of the tab row.
            let controls = if multiple && active {
                self.strip.actions.append(&header.new_tab);
                &self.strip.end
            } else {
                header.actions.prepend(&header.new_tab);
                &header.actions
            };
            header.place_row(match (self.split_contains(tab.id), active) {
                (false, _) => layout::RowPlace::InPane,
                (true, true) => layout::RowPlace::Shared(&self.shared_row),
                (true, false) => layout::RowPlace::Hidden,
            });
            for control in [&header.minimize, &header.maximize, &header.close] {
                controls.append(control);
            }
            self.show_window_buttons(tab, true);
            // A lone tab has New in its row of tools for this.
            header.new_tab.set_visible(multiple && active);
            header
                .close
                .set_visible((!multiple || active) && self.preferences.window_show_close());
        }
        self.strip.hints(self.hints.get());
        self.refresh_quick_actions();
    }

    fn select_index(&self, index: usize) {
        let id = self.tabs.borrow().get(index).map(|tab| tab.id);
        if let Some(id) = id {
            self.select(id);
        }
    }

    /// One bar for all tabs, which acts on the tab in view.
    fn install_shelf(self: &Rc<Self>, shell: &gtk::Box) {
        let weak = Rc::downgrade(self);
        let bar = crate::ui::shelf::Bar::new(move || Some(weak.upgrade()?.active_browser()));
        shell.append(&bar.widget);
        self.shelf.replace(Some(bar));
    }

    fn install_actions(self: &Rc<Self>, window: &gtk::ApplicationWindow) {
        let sidebar_drag =
            gio::SimpleAction::new("sidebar-tab-drag", Some(&bool::static_variant_type()));
        let weak = Rc::downgrade(self);
        sidebar_drag.connect_activate(move |_, parameter| {
            if let Some(state) = weak.upgrade() {
                let active = parameter
                    .and_then(|value| value.get::<bool>())
                    .unwrap_or(false);
                state.strip.show_open_drop(active && !state.blocked());
            }
        });
        window.add_action(&sidebar_drag);

        self.install_compare_action(window);
        let create = gio::SimpleAction::new("new-tab", None);
        let weak = Rc::downgrade(self);
        create.connect_activate(move |_, _| {
            if let Some(state) = weak.upgrade() {
                state.new_tab();
            }
        });
        window.add_action(&create);

        let close = gio::SimpleAction::new("close-tab", None);
        let weak = Rc::downgrade(self);
        close.connect_activate(move |_, _| {
            if let Some(state) = weak.upgrade() {
                state.close(state.active.get());
            }
        });
        window.add_action(&close);

        let reopen = gio::SimpleAction::new("reopen-tab", None);
        let weak = Rc::downgrade(self);
        reopen.connect_activate(move |_, _| {
            if let Some(state) = weak.upgrade() {
                state.reopen_closed_tab();
            }
        });
        window.add_action(&reopen);

        let previous = gio::SimpleAction::new("previous-tab", None);
        let weak = Rc::downgrade(self);
        previous.connect_activate(move |_, _| {
            if let Some(state) = weak.upgrade() {
                state.cycle(-1);
            }
        });
        window.add_action(&previous);

        let select = gio::SimpleAction::new("select-tab", Some(&u32::static_variant_type()));
        let weak = Rc::downgrade(self);
        select.connect_activate(move |_, parameter| {
            if let Some(state) = weak.upgrade()
                && let Some(index) = parameter.and_then(|value| value.get::<u32>())
            {
                state.select_index(index as usize);
            }
        });
        window.add_action(&select);

        // Window actions let menu rows and gestures reach this `TabWindow`.
        let open_tab = gio::SimpleAction::new("open-tab-at", Some(&String::static_variant_type()));
        let weak = Rc::downgrade(self);
        open_tab.connect_activate(move |_, parameter| {
            if let (Some(state), Some(location)) = (weak.upgrade(), action_location(parameter)) {
                state.open_in_new_tab(location);
            }
        });
        window.add_action(&open_tab);

        let open_window =
            gio::SimpleAction::new("open-window-at", Some(&String::static_variant_type()));
        let weak = Rc::downgrade(self);
        open_window.connect_activate(move |_, parameter| {
            if let (Some(state), Some(location)) = (weak.upgrade(), action_location(parameter)) {
                state.open_in_new_window(location);
            }
        });
        window.add_action(&open_window);
        // Last, because it also turns off commands added above.
        self.install_quick_actions(window);
    }

    fn cycle(&self, delta: i32) {
        let tabs = self.tabs.borrow();
        let current = tabs
            .iter()
            .position(|tab| tab.id == self.active.get())
            .unwrap_or(0);
        let index = (current as i32 + delta).rem_euclid(tabs.len() as i32) as usize;
        let id = tabs[index].id;
        drop(tabs);
        self.select(id);
    }

    fn reorder(&self, source: u64, target: u64) {
        let tabs = self.tabs.borrow();
        let (Some(from), Some(to)) = (
            tabs.iter().position(|tab| tab.id == source),
            tabs.iter().position(|tab| tab.id == target),
        ) else {
            return;
        };
        drop(tabs);
        self.reorder_at(source, to + usize::from(from < to));
    }

    fn reorder_at(&self, source: u64, insertion: usize) {
        if self.blocked() {
            return;
        }
        let mut tabs = self.tabs.borrow_mut();
        let Some(from) = tabs.iter().position(|tab| tab.id == source) else {
            return;
        };
        if insertion > tabs.len() {
            return;
        }
        let to = insertion - usize::from(from < insertion);
        if from == to {
            return;
        }
        let tab = tabs.remove(from);
        tabs.insert(to, tab);
        self.strip
            .reorder(&tabs.iter().map(|tab| tab.id).collect::<Vec<_>>());
        self.strip.hints(self.hints.get());
        drop(tabs);
        self.persist_session();
    }

    fn move_active_tab(&self, delta: i32) {
        let tabs = self.tabs.borrow();
        let Some(current) = tabs.iter().position(|tab| tab.id == self.active.get()) else {
            return;
        };
        let target = current
            .checked_add_signed(delta as isize)
            .and_then(|index| tabs.get(index))
            .map(|tab| tab.id);
        drop(tabs);
        if let Some(target) = target {
            self.reorder(self.active.get(), target);
        }
    }

    fn show_hints(&self, show: bool) {
        if self.hints.replace(show) != show {
            self.strip.hints(show);
        }
    }

    fn persist_session(&self) {
        if !self.persist || self.restoring.get() {
            return;
        }
        if !self.preferences.restore_tabs() {
            tabs_session::remove();
            return;
        }
        let (locations, active, split) = self.open_locations(|_| true);
        if !locations.is_empty() {
            tabs_session::save(&locations, active, split);
        }
    }

    /// The folders of the open tabs that `keep` accepts, the active one's place and the split.
    fn open_locations(
        &self,
        keep: impl Fn(&Location) -> bool,
    ) -> (Vec<Location>, usize, Option<tabs_session::SessionSplit>) {
        let tabs = self.tabs.borrow();
        let mut locations = Vec::with_capacity(tabs.len());
        let mut ids = Vec::with_capacity(tabs.len());
        let mut active = 0;
        for tab in tabs.iter() {
            let Some(location) = tab.location().filter(&keep) else {
                continue;
            };
            if tab.id == self.active.get() {
                active = locations.len();
            }
            locations.push(location);
            ids.push(tab.id);
        }
        drop(tabs);
        let split = self.session_split(&ids);
        (locations, active, split)
    }

    pub(in crate::ui::window) fn try_restore(self: &Rc<Self>) -> bool {
        if !self.preferences.restore_tabs() {
            return false;
        }
        let Some(session) = tabs_session::load_restorable() else {
            return false;
        };
        if session.tabs.is_empty() {
            return false;
        }
        self.restore_session(session);
        true
    }

    pub(in crate::ui::window) fn restore_session(
        self: &Rc<Self>,
        session: tabs_session::RestoredSession,
    ) {
        if session.tabs.is_empty() || self.blocked() {
            return;
        }
        self.restoring.set(true);
        let active = session.active.min(session.tabs.len() - 1);
        for (index, location) in session.tabs.into_iter().enumerate() {
            if index > 0 {
                self.add(None);
            }
            self.reopen(&self.active_tab(), location);
        }
        self.select_index(active);
        if let Some(split) = session.split {
            self.restore_split(split);
        }
        self.restoring.set(false);
    }

    fn reopen(self: &Rc<Self>, tab: &Tab, location: Location) {
        if location.native_path().is_none() {
            tab.content.browser.navigate_location(location);
            return;
        }
        self.await_location(tab, location.clone());
        let weak = Rc::downgrade(self);
        let id = tab.id;
        super::super::open_checked(&tab.content.browser.browser(), location, move || {
            let Some(state) = weak.upgrade() else {
                return;
            };
            let tab = state.tabs.borrow().iter().find(|tab| tab.id == id).cloned();
            let Some(tab) = tab else {
                return;
            };
            tab.checking.take();
            if state.tabs.borrow().len() > 1 && !state.blocked() {
                state.discard(id);
            } else {
                super::super::open_default_folder(
                    &tab.content.browser.browser(),
                    &state.preferences,
                );
            }
        });
    }

    fn handle_key(self: &Rc<Self>, press: &KeyPress) -> glib::Propagation {
        if press.is(ESCAPE_ANY) && self.strip.cancel_drag() {
            return glib::Propagation::Stop;
        }
        // GDK reports a modifier key's state from before its own press.
        self.show_hints((press.modifiers() | press.modifier_key()) == TAB_NUMBERS.modifiers());
        if self.blocked() || !is_tab_shortcut(press) {
            return glib::Propagation::Proceed;
        }
        self.active_tab().content.footer.shortcuts.cancel_chord();
        if press.is(TAB_NEW) {
            self.new_tab();
        } else if press.is(TAB_CLOSE) {
            self.close(self.active.get());
        } else if press.is(TAB_REOPEN) {
            self.reopen_closed_tab();
        } else if press.is(TAB_NEXT) {
            self.cycle(1);
        } else if press.is(TAB_PREVIOUS) {
            self.cycle(-1);
        } else if press.is(TAB_MOVE_LEFT) {
            self.move_active_tab(-1);
        } else if press.is(TAB_MOVE_RIGHT) {
            self.move_active_tab(1);
        } else if press.is(SPLIT_VIEW) {
            self.toggle_split();
        } else if press.is(SPLIT_DIRECTION) {
            self.flip_split();
        } else if press.is(SPLIT_COPY) {
            self.transfer_to_other_pane(false);
        } else if press.is(SPLIT_MOVE) {
            self.transfer_to_other_pane(true);
        } else if let Some(digit) = tab_number(press) {
            self.select_index(tab_index(digit));
        }
        glib::Propagation::Stop
    }

    fn install_keys(self: &Rc<Self>, window: &gtk::ApplicationWindow) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        keys::on_press(&keys, move |_, press| {
            weak.upgrade()
                .map_or(glib::Propagation::Proceed, |state| state.handle_key(press))
        });
        let weak = Rc::downgrade(self);
        keys::on_release(&keys, move |_, press| {
            if let Some(state) = weak.upgrade() {
                state.show_hints(
                    press.modifiers().difference(press.modifier_key()) == TAB_NUMBERS.modifiers(),
                );
            }
        });
        window.add_controller(keys);
    }
}

/// Copies and moves can be stopped to close; anything else has to end first.
fn running_operations(browsers: Vec<Rc<Browser>>) -> Option<CloseBlocker> {
    let transfers = browsers
        .iter()
        .any(|browser| browser.has_running_transfer());
    if !transfers
        && !browsers
            .iter()
            .any(|browser| browser.has_background_operations())
    {
        return None;
    }
    let stop = transfers.then(|| {
        let running = browsers.clone();
        Stoppable {
            cancel: Rc::new(move || {
                for browser in &browsers {
                    browser.cancel_transfers();
                }
            }),
            running: Rc::new(move || running.iter().any(|browser| browser.has_running_transfer())),
        }
    });
    Some(operations_active(stop))
}

pub(in crate::ui::window) fn is_tab_shortcut(press: &KeyPress) -> bool {
    press.is_any(&[
        TAB_NEW,
        TAB_CLOSE,
        TAB_REOPEN,
        TAB_NEXT,
        TAB_PREVIOUS,
        TAB_MOVE_LEFT,
        TAB_MOVE_RIGHT,
        SPLIT_VIEW,
        SPLIT_DIRECTION,
        SPLIT_COPY,
        SPLIT_MOVE,
    ]) || tab_number(press).is_some()
}

/// A tab digit, unless the key types the `+` or `−` of a text size shortcut,
/// as the 1 key does with Shift on Swiss German. Only the primary enlarging
/// key counts, so German Shift+0, which types `=`, still selects tab 10.
fn tab_number(press: &KeyPress) -> Option<u8> {
    if TEXT_LARGER
        .primary()
        .is_some_and(|primary| press.is(primary))
        || press.is(TEXT_SMALLER)
    {
        return None;
    }
    press.digit_in(TAB_NUMBERS)
}

fn action_location(parameter: Option<&glib::Variant>) -> Option<Location> {
    let uri = parameter?.get::<String>()?;
    location_for_file(&gio::File::for_uri(&uri))
}

/// The tab a digit selects: 1 is the first tab and 0 the tenth.
pub(in crate::ui::window) fn tab_index(digit: u8) -> usize {
    (usize::from(digit) + 9) % 10
}

fn tab_label(location: Option<&Location>) -> String {
    let Some(location) = location else {
        return crate::i18n::tr("Home");
    };
    if let Some(path) = location.native_path() {
        if Some(path)
            == std::env::var_os("HOME")
                .as_deref()
                .map(std::path::Path::new)
        {
            return "~".into();
        }
        return path
            .file_name()
            .map_or_else(|| "/".into(), |name| name.to_string_lossy().into_owned());
    }
    location.display_name()
}
