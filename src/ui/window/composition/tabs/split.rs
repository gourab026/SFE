// SPDX-License-Identifier: MIT
//! Split view: two tabs shown side by side or stacked, each a full browser
//! with its own preview. The focused half is the active tab; the other half
//! keeps rendering but takes no keys until it is clicked.

use std::rc::Rc;

use gtk::{gio, glib, prelude::*};

use super::{Tab, TabWindow};
use crate::ui::tabs_session::SessionSplit;
use crate::ui::window::keyboard::{SPLIT_INACTIVE, TAB_MOVING};

const SPLIT_PAGE: &str = "split";

pub(super) struct Split {
    pub(super) paned: gtk::Paned,
    pub(super) start: u64,
    pub(super) end: u64,
    clicks: Vec<(glib::WeakRef<gtk::Widget>, gtk::GestureClick)>,
    hidden_sidebar: Option<HiddenSidebar>,
}

/// The second half's sidebar, lifted out of its pane so only one shows.
struct HiddenSidebar {
    pane: glib::WeakRef<gtk::Paned>,
    sidebar: gtk::Widget,
    position: i32,
}

impl HiddenSidebar {
    fn lift(sidebar: &gtk::Widget) -> Option<Self> {
        let pane = sidebar.parent().and_downcast::<gtk::Paned>()?;
        let position = pane.position();
        pane.set_start_child(None::<&gtk::Widget>);
        Some(Self {
            pane: pane.downgrade(),
            sidebar: sidebar.clone(),
            position,
        })
    }

    fn restore(self) {
        if let Some(pane) = self.pane.upgrade() {
            pane.set_start_child(Some(&self.sidebar));
            pane.set_position(self.position);
        }
    }
}

/// Keeps the moving mark on tabs while split view re-parents them.
struct Moving(Vec<gtk::Widget>);

impl Moving {
    fn mark<'a>(tabs: impl IntoIterator<Item = &'a Rc<Tab>>) -> Self {
        let widgets: Vec<gtk::Widget> = tabs
            .into_iter()
            .map(|tab| tab.content.overlay.clone().upcast())
            .collect();
        for widget in &widgets {
            widget.add_css_class(TAB_MOVING);
        }
        Self(widgets)
    }
}

impl Drop for Moving {
    fn drop(&mut self) {
        for widget in &self.0 {
            widget.remove_css_class(TAB_MOVING);
        }
    }
}

impl Split {
    pub(super) fn contains(&self, id: u64) -> bool {
        self.start == id || self.end == id
    }

    fn other(&self, id: u64) -> u64 {
        if self.start == id {
            self.end
        } else {
            self.start
        }
    }
}

impl TabWindow {
    pub(super) fn split_contains(&self, id: u64) -> bool {
        self.split
            .borrow()
            .as_ref()
            .is_some_and(|split| split.contains(id))
    }

    pub(super) fn toggle_split(self: &Rc<Self>) {
        if self.split.borrow().is_some() {
            self.leave_split();
        } else {
            self.enter_split();
        }
        self.persist_session();
    }

    /// Opens the current folder in a new tab beside the active one.
    fn enter_split(self: &Rc<Self>) {
        let first = self.active_tab();
        self.add(first.location());
        let second = self.active_tab();
        if second.id != first.id {
            self.join_split(&first, &second, gtk::Orientation::Horizontal);
        }
    }

    /// Shows the session's split again, keeping the active tab focused when it is a half.
    pub(super) fn restore_split(self: &Rc<Self>, saved: SessionSplit) {
        let tabs = self.tabs.borrow().clone();
        let (Some(first), Some(second)) = (tabs.get(saved.start), tabs.get(saved.end)) else {
            return;
        };
        if first.id == second.id || self.split.borrow().is_some() {
            return;
        }
        let active = self.active.get();
        if active != first.id && active != second.id {
            self.select_pane(second.id);
        }
        let orientation = if saved.stacked {
            gtk::Orientation::Vertical
        } else {
            gtk::Orientation::Horizontal
        };
        self.join_split(first, second, orientation);
    }

    /// The split halves by their position among the saved tabs `ids`.
    pub(super) fn session_split(&self, ids: &[u64]) -> Option<SessionSplit> {
        let split = self.split.borrow();
        let split = split.as_ref()?;
        let position = |id| ids.iter().position(|saved| *saved == id);
        Some(SessionSplit {
            start: position(split.start)?,
            end: position(split.end)?,
            stacked: split.paned.orientation() == gtk::Orientation::Vertical,
        })
    }

    pub(super) fn join_split(
        self: &Rc<Self>,
        first: &Rc<Tab>,
        second: &Rc<Tab>,
        orientation: gtk::Orientation,
    ) {
        let _moving = Moving::mark([first, second]);
        self.stack.remove(&first.content.overlay);
        self.stack.remove(&second.content.overlay);
        let paned = gtk::Paned::new(orientation);
        paned.add_css_class("split-view");
        paned.set_wide_handle(false);
        paned.set_resize_start_child(true);
        paned.set_resize_end_child(true);
        paned.set_shrink_start_child(false);
        paned.set_shrink_end_child(false);
        paned.set_start_child(Some(&first.content.overlay));
        paned.set_end_child(Some(&second.content.overlay));
        self.stack.add_named(&paned, Some(SPLIT_PAGE));
        self.stack.set_visible_child(&paned);
        let clicks = [first, second]
            .into_iter()
            .map(|tab| self.activate_on_click(tab))
            .collect();
        second.content.header.sidebar_toggle.set_visible(false);
        let hidden_sidebar = HiddenSidebar::lift(&second.content.sidebar.widget);
        *self.split.borrow_mut() = Some(Split {
            paned,
            start: first.id,
            end: second.id,
            clicks,
            hidden_sidebar,
        });
        self.place_window_buttons();
        self.refresh_chrome();
        self.enable_comparing(true);
        self.mark_split_panes();
        self.share_presence();
        self.active_tab().content.browser.browser().focus_active();
    }

    /// Returns both halves to ordinary tabs, keeping the active one in view.
    pub(super) fn leave_split(&self) {
        let Some(mut split) = self.split.borrow_mut().take() else {
            return;
        };
        for (widget, click) in &split.clicks {
            if let Some(widget) = widget.upgrade() {
                widget.remove_controller(click);
            }
        }
        let tabs = self.tabs.borrow().clone();
        let _moving = Moving::mark(tabs.iter().filter(|tab| split.contains(tab.id)));
        if let Some(hidden) = split.hidden_sidebar.take() {
            hidden.restore();
        }
        split.paned.set_start_child(None::<&gtk::Widget>);
        split.paned.set_end_child(None::<&gtk::Widget>);
        self.stack.remove(&split.paned);
        for tab in tabs.iter().filter(|tab| split.contains(tab.id)) {
            tab.content.overlay.remove_css_class(SPLIT_INACTIVE);
            self.show_window_buttons(tab, true);
            tab.content.header.sidebar_toggle.set_visible(true);
            tab.content.footer.shortcuts.show_hint_here(true);
            self.stack
                .add_named(&tab.content.overlay, Some(&tab.id.to_string()));
        }
        if let Some(active) = tabs.iter().find(|tab| tab.id == self.active.get()) {
            self.stack.set_visible_child(&active.content.overlay);
        }
        for tab in &tabs {
            sync_split_button(&tab.content.header.split, false);
        }
        self.enable_comparing(false);
        self.refresh_chrome();
        self.share_presence();
    }

    /// Split halves share one toolbar on the tab row; it acts on the focused half.
    pub(super) fn place_tools(&self, tab: &Tab) {
        let header = &tab.content.header;
        if let Some(parent) = header.tools.parent().and_downcast::<gtk::Box>() {
            parent.remove(&header.tools);
        }
        let active = tab.id == self.active.get();
        let split = self.split_contains(tab.id);
        if split && active {
            self.strip.end.prepend(&header.tools);
        } else {
            let after = header
                .new_tab
                .parent()
                .filter(|parent| parent == header.actions.upcast_ref::<gtk::Widget>())
                .map(|_| &header.new_tab);
            header.actions.insert_child_after(&header.tools, after);
        }
        header.tools.set_visible(active || !split);
    }

    pub(super) fn flip_split(&self) {
        if let Some(split) = self.split.borrow().as_ref() {
            let next = match split.paned.orientation() {
                gtk::Orientation::Horizontal => gtk::Orientation::Vertical,
                _ => gtk::Orientation::Horizontal,
            };
            split.paned.set_orientation(next);
        }
        self.place_window_buttons();
        self.persist_session();
    }

    /// Keeps one set of window buttons, top right, and one F1 hint, bottom left.
    fn place_window_buttons(&self) {
        let Some((start, end, side_by_side)) = self.split.borrow().as_ref().map(|split| {
            (
                split.start,
                split.end,
                split.paned.orientation() == gtk::Orientation::Horizontal,
            )
        }) else {
            return;
        };
        let top_right = if side_by_side { end } else { start };
        let bottom_left = if side_by_side { start } else { end };
        for tab in self.tabs.borrow().iter() {
            if tab.id == start || tab.id == end {
                self.show_window_buttons(tab, tab.id == top_right);
                tab.content
                    .footer
                    .shortcuts
                    .show_hint_here(tab.id == bottom_left);
            }
        }
    }

    /// With several tabs only the active tab's buttons show, on the tab row;
    /// a lone tab keeps its own in the header.
    pub(super) fn show_window_buttons(&self, tab: &Tab, _shown: bool) {
        let shown = self.tabs.borrow().len() < 2 || tab.id == self.active.get();
        let header = &tab.content.header;
        header
            .minimize
            .set_visible(shown && self.preferences.window_show_minimize());
        header
            .maximize
            .set_visible(shown && self.preferences.window_show_maximize());
    }

    /// Marks the unfocused half so its keyboard dispatcher stands down.
    pub(super) fn mark_split_panes(&self) {
        let active = self.active.get();
        for tab in self.tabs.borrow().iter() {
            sync_split_button(&tab.content.header.split, self.split_contains(tab.id));
            let inactive = self.split_contains(tab.id) && tab.id != active;
            if inactive {
                tab.content.overlay.add_css_class(SPLIT_INACTIVE);
            } else {
                tab.content.overlay.remove_css_class(SPLIT_INACTIVE);
            }
        }
    }

    /// Enabled only while split, which is also when folder menus offer it.
    pub(super) fn install_compare_action(self: &Rc<Self>, window: &gtk::ApplicationWindow) {
        let compare = gio::SimpleAction::new("compare-halves", None);
        compare.set_enabled(false);
        let weak = Rc::downgrade(self);
        compare.connect_activate(move |_, _| {
            if let Some(state) = weak.upgrade() {
                state.compare_halves();
            }
        });
        window.add_action(&compare);
    }

    fn enable_comparing(&self, enabled: bool) {
        let compare = self
            .window
            .upgrade()
            .and_then(|window| window.lookup_action("compare-halves"))
            .and_downcast::<gio::SimpleAction>();
        if let Some(compare) = compare {
            compare.set_enabled(enabled);
        }
    }

    fn compare_halves(&self) {
        let Some(other) = self
            .split
            .borrow()
            .as_ref()
            .map(|split| split.other(self.active.get()))
        else {
            return;
        };
        let folder = |id: u64| {
            let tabs = self.tabs.borrow();
            let tab = tabs.iter().find(|tab| tab.id == id)?;
            Some(tab.location()?.native_path()?.to_path_buf())
        };
        if let (Some(here), Some(there)) = (folder(self.active.get()), folder(other)) {
            self.active_browser().show_folder_comparison([here, there]);
        }
    }

    fn activate_on_click(
        self: &Rc<Self>,
        tab: &Rc<Tab>,
    ) -> (glib::WeakRef<gtk::Widget>, gtk::GestureClick) {
        let click = gtk::GestureClick::new();
        click.set_button(0);
        click.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        let id = tab.id;
        click.connect_pressed(move |_, _, _, _| {
            if let Some(state) = weak.upgrade()
                && state.active.get() != id
            {
                state.select_pane(id);
            }
        });
        let widget: gtk::Widget = tab.content.overlay.clone().upcast();
        widget.add_controller(click.clone());
        (widget.downgrade(), click)
    }

    /// Copies or moves the active half's selection into the other half's folder.
    pub(super) fn transfer_to_other_pane(&self, moving: bool) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        if gtk::prelude::RootExt::focus(&window).is_some_and(|focus| focus.is::<gtk::Text>()) {
            return;
        }
        let Some(other) = self
            .split
            .borrow()
            .as_ref()
            .map(|split| split.other(self.active.get()))
        else {
            return;
        };
        let source = self.active_tab();
        let Some(destination) = self
            .tabs
            .borrow()
            .iter()
            .find(|tab| tab.id == other)
            .and_then(|tab| tab.location())
        else {
            return;
        };
        let view = &source.content.browser;
        let result = view
            .transfer_targets(moving)
            .and_then(|entries| view.transfer_to_location(entries, destination, moving));
        if let Err(reason) = result {
            source
                .content
                .footer
                .shortcuts
                .show_feedback(&crate::i18n::tr(reason));
        }
    }
}

/// While split, the split button reads as pressed and says it closes the split.
pub(super) fn sync_split_button(button: &gtk::Button, split: bool) {
    let keys = crate::ui::keys::Keys::One(crate::ui::keys::bindings::SPLIT_VIEW.shown());
    let (message, label) = if split {
        ("Close split view (%{keys})", "Close split view")
    } else {
        ("Split the view (%{keys})", "Split the view")
    };
    button.set_tooltip_text(Some(&crate::ui::shortcut_reference::with_keys(
        message, keys,
    )));
    crate::ui::accessibility::set_label(button, &crate::i18n::tr(label));
    if split {
        button.add_css_class("split-on");
    } else {
        button.remove_css_class("split-on");
    }
}
