// SPDX-License-Identifier: MIT
//! Split view: two or four tabs shown at once, each a full browser with its own
//! header. The focused pane is the active tab; the others keep rendering but
//! take no keys until they are clicked.

use std::rc::Rc;

use gtk::{gio, glib, prelude::*};

use super::{
    Tab, TabWindow,
    panes::{self, PaneLayout},
};
use crate::ui::tabs_session::SessionSplit;
use crate::ui::window::keyboard::{SPLIT_INACTIVE, TAB_MOVING};

mod dividers;
mod shared_sidebar;
use dividers::pane_divider;
use shared_sidebar::{LiftedSidebar, SharedSidebar};

const SPLIT_PAGE: &str = "split";
/// Dragging a divider reports every pixel; the session is saved once it rests.
const DIVIDER_SAVE_DELAY: std::time::Duration = std::time::Duration::from_millis(400);

pub(super) struct Split {
    /// The divider of two panes, or the one between the rows of four.
    pub(super) paned: gtk::Paned,
    /// The dividers inside the rows of four panes.
    rows: Vec<gtk::Paned>,
    /// The tabs in reading order.
    pub(super) panes: Vec<u64>,
    clicks: Vec<(glib::WeakRef<gtk::Widget>, gtk::GestureClick)>,
    lifted: Vec<LiftedSidebar>,
    sidebar: Option<SharedSidebar>,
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
        self.panes.contains(&id)
    }

    pub(super) fn layout(&self) -> PaneLayout {
        if self.panes.len() == 4 {
            PaneLayout::Four
        } else if self.paned.orientation() == gtk::Orientation::Vertical {
            PaneLayout::Stacked
        } else {
            PaneLayout::SideBySide
        }
    }

    /// The other half of two panes.
    pub(super) fn other(&self, id: u64) -> Option<u64> {
        match self.panes[..] {
            [start, end] if start == id => Some(end),
            [start, end] if end == id => Some(start),
            _ => None,
        }
    }

    fn page(&self) -> &gtk::Paned {
        self.sidebar
            .as_ref()
            .map_or(&self.paned, |sidebar| &sidebar.paned)
    }

    pub(super) fn dividers(&self) -> Option<[u16; 2]> {
        let main = dividers::share(&self.paned);
        let columns = self.rows.first().and_then(dividers::share);
        (main.is_some() || columns.is_some()).then(|| {
            [
                main.unwrap_or(dividers::HALF),
                columns.unwrap_or(dividers::HALF),
            ]
        })
    }

    /// Takes the widgets apart again, leaving every tab without a parent.
    fn dismantle(&mut self) {
        for (widget, click) in &self.clicks {
            if let Some(widget) = widget.upgrade() {
                widget.remove_controller(click);
            }
        }
        if let Some(sidebar) = &self.sidebar {
            sidebar.release();
        }
        for lifted in self.lifted.drain(..) {
            lifted.restore();
        }
        for paned in self.rows.iter().chain([&self.paned]) {
            paned.set_start_child(None::<&gtk::Widget>);
            paned.set_end_child(None::<&gtk::Widget>);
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

    pub(super) fn layout(&self) -> PaneLayout {
        self.split
            .borrow()
            .as_ref()
            .map_or(PaneLayout::One, Split::layout)
    }

    /// The tabs in view, the active one alone while the window is not split.
    pub(super) fn shown_panes(&self) -> Vec<u64> {
        self.split
            .borrow()
            .as_ref()
            .map_or_else(|| vec![self.active.get()], |split| split.panes.clone())
    }

    pub(super) fn toggle_split(self: &Rc<Self>) {
        if self.split.borrow().is_some() {
            self.leave_split();
        } else {
            self.enter_split(PaneLayout::SideBySide);
        }
        self.persist_session();
    }

    pub(super) fn set_layout(self: &Rc<Self>, layout: PaneLayout) {
        let current = self.layout();
        if layout == current || self.blocked() {
            return;
        }
        match (current, layout) {
            (_, PaneLayout::One) => self.leave_split(),
            (_, PaneLayout::Four) if self.four_refusal().is_none() => self.enter_four(),
            (_, PaneLayout::Four) => return,
            (PaneLayout::One, _) => self.enter_split(layout),
            (PaneLayout::Four, _) => {
                let kept = panes::narrowed(&self.shown_panes(), self.active.get(), layout);
                self.show_panes(layout, &kept);
            }
            _ => return self.flip_split(),
        }
        self.persist_session();
    }

    /// Opens the current folder in a new tab beside the active one.
    fn enter_split(self: &Rc<Self>, layout: PaneLayout) {
        let first = self.active_tab();
        self.add(first.location());
        let second = self.active_tab();
        if second.id != first.id {
            self.join_split(layout, &[first, second]);
        }
    }

    /// Adds the next tabs to the ones in view, and new ones on the current folder
    /// when there are too few.
    fn enter_four(self: &Rc<Self>) {
        let (layout, shown) = (self.layout(), self.shown_panes());
        let active = self.active_tab();
        self.leave_split();
        let open: Vec<_> = self.tabs.borrow().iter().map(|tab| tab.id).collect();
        let mut joining = panes::joining(&open, &shown);
        while shown.len() + joining.len() < 4 {
            self.add(active.location());
            let added = self.active.get();
            if added == active.id || joining.contains(&added) {
                return;
            }
            joining.push(added);
        }
        self.select_pane(active.id);
        self.show_panes(PaneLayout::Four, &panes::grown(layout, &shown, &joining));
    }

    /// Shows the tabs `ids` in `layout`, replacing any split.
    pub(super) fn show_panes(self: &Rc<Self>, layout: PaneLayout, ids: &[u64]) {
        self.leave_split();
        let tabs: Vec<_> = {
            let open = self.tabs.borrow();
            ids.iter()
                .filter_map(|id| open.iter().find(|tab| tab.id == *id).cloned())
                .collect()
        };
        if tabs.len() == ids.len() {
            self.join_split(layout, &tabs);
        }
    }

    /// Why four panes cannot be chosen now.
    pub(super) fn four_refusal(&self) -> Option<String> {
        if self.layout() == PaneLayout::Four {
            return None;
        }
        let (mut width, mut height) = (self.stack.width(), self.stack.height());
        if width <= 0 || height <= 0 {
            // A session is restored before the window has a size.
            let window = self.window.upgrade()?;
            (width, height) = window.default_size();
            if window.is_maximized() || width <= 0 || height <= 0 {
                return None;
            }
        }
        let shown = self.shown_panes();
        let sidebar = self
            .tabs
            .borrow()
            .iter()
            .filter(|tab| shown.contains(&tab.id))
            .map(|tab| &tab.content.sidebar.widget)
            .filter(|sidebar| sidebar.is_mapped())
            .map(|sidebar| sidebar.width())
            .max()
            .unwrap_or(0);
        let scale = self.preferences.interface_scale();
        (!panes::fits_four(width - sidebar, height, scale))
            .then(|| crate::i18n::tr("This window is too small for four panes"))
    }

    /// Shows the session's split again, keeping the active tab focused when it is a pane.
    pub(super) fn restore_split(self: &Rc<Self>, saved: SessionSplit) {
        if self.split.borrow().is_some() {
            return;
        }
        let open = self.tabs.borrow().clone();
        let four = saved.below.filter(|_| self.four_refusal().is_none());
        let layout = match four {
            Some(_) => PaneLayout::Four,
            None if saved.stacked => PaneLayout::Stacked,
            None => PaneLayout::SideBySide,
        };
        let mut shown: Vec<Rc<Tab>> = Vec::new();
        for position in [saved.start, saved.end]
            .into_iter()
            .chain(four.into_iter().flatten())
        {
            let Some(tab) = open.get(position) else {
                return;
            };
            if shown.iter().any(|pane| pane.id == tab.id) {
                return;
            }
            shown.push(tab.clone());
        }
        let active = self.active.get();
        if !shown.iter().any(|tab| tab.id == active) {
            self.select_pane(shown[1].id);
        }
        self.join_split(layout, &shown);
        // Four panes that did not fit leave dividers meant for another layout.
        self.place_dividers(
            saved
                .dividers
                .filter(|_| saved.below.is_some() == four.is_some()),
        );
    }

    pub(super) fn place_dividers(&self, shares: Option<[u16; 2]>) {
        if let Some([main, columns]) = shares
            && let Some(split) = self.split.borrow().as_ref()
        {
            dividers::place(&split.paned, main);
            for row in &split.rows {
                dividers::place(row, columns);
            }
        }
    }

    /// The panes by their position among the saved tabs `ids`.
    pub(super) fn session_split(&self, ids: &[u64]) -> Option<SessionSplit> {
        let split = self.split.borrow();
        let split = split.as_ref()?;
        let positions: Vec<_> = split
            .panes
            .iter()
            .map(|id| ids.iter().position(|saved| saved == id))
            .collect::<Option<_>>()?;
        let (&[start, end], below) = positions.split_first_chunk()?;
        Some(SessionSplit {
            start,
            end,
            stacked: split.layout() == PaneLayout::Stacked,
            below: below.try_into().ok(),
            dividers: split.dividers(),
        })
    }

    pub(super) fn join_split(self: &Rc<Self>, layout: PaneLayout, tabs: &[Rc<Tab>]) {
        let _moving = Moving::mark(tabs);
        for tab in tabs {
            self.stack.remove(&tab.content.overlay);
        }
        let split = self.build_split(layout, tabs);
        self.stack.add_named(split.page(), Some(SPLIT_PAGE));
        self.stack.set_visible_child(split.page());
        self.follow_dividers(&split);
        *self.split.borrow_mut() = Some(split);
        if layout == PaneLayout::Four {
            withhold_previews(tabs);
        }
        self.place_window_buttons();
        self.refresh_chrome();
        self.enable_comparing(layout != PaneLayout::Four);
        self.mark_split_panes();
        self.share_presence();
        self.active_tab().content.browser.browser().focus_active();
    }

    fn build_split(self: &Rc<Self>, layout: PaneLayout, tabs: &[Rc<Tab>]) -> Split {
        for tab in &tabs[1..] {
            tab.content.header.sidebar_toggle.set_visible(false);
        }
        let four = layout == PaneLayout::Four;
        let lifted = tabs[usize::from(!four)..]
            .iter()
            .filter_map(|tab| LiftedSidebar::lift(tab))
            .collect();
        let paned = pane_divider(if layout == PaneLayout::SideBySide {
            gtk::Orientation::Horizontal
        } else {
            gtk::Orientation::Vertical
        });
        let mut rows = Vec::new();
        if four {
            for pair in tabs.chunks(2) {
                let row = pane_divider(gtk::Orientation::Horizontal);
                fill(&row, [&pair[0].content.overlay, &pair[1].content.overlay]);
                dividers::halve(&row);
                rows.push(row);
            }
            fill(&paned, [&rows[0], &rows[1]]);
            dividers::halve(&paned);
            dividers::align([&rows[0], &rows[1]]);
        } else {
            fill(&paned, [&tabs[0].content.overlay, &tabs[1].content.overlay]);
        }
        let sidebar = four.then(|| {
            let states = tabs
                .iter()
                .map(|tab| Rc::downgrade(&tab.content.sidebar.state))
                .collect();
            SharedSidebar::beside(&paned, states)
        });
        Split {
            paned,
            rows,
            panes: tabs.iter().map(|tab| tab.id).collect(),
            clicks: tabs.iter().map(|tab| self.activate_on_click(tab)).collect(),
            lifted,
            sidebar,
        }
    }

    fn follow_dividers(self: &Rc<Self>, split: &Split) {
        for paned in split.rows.iter().chain([&split.paned]) {
            let weak = Rc::downgrade(self);
            paned.connect_position_notify(move |paned| {
                let Some(state) = weak.upgrade().filter(|_| paned.is_position_set()) else {
                    return;
                };
                if state.divider_save.replace(true) {
                    return;
                }
                let weak = Rc::downgrade(&state);
                glib::timeout_add_local_once(DIVIDER_SAVE_DELAY, move || {
                    if let Some(state) = weak.upgrade() {
                        state.divider_save.set(false);
                        // A closing window has already let its tabs go.
                        if !state.tabs.borrow().is_empty() {
                            state.persist_session();
                        }
                    }
                });
            });
        }
    }

    /// Returns every pane to an ordinary tab, keeping the active one in view.
    pub(super) fn leave_split(&self) {
        let Some(mut split) = self.split.borrow_mut().take() else {
            return;
        };
        let tabs = self.tabs.borrow().clone();
        let _moving = Moving::mark(tabs.iter().filter(|tab| split.contains(tab.id)));
        split.dismantle();
        self.stack.remove(split.page());
        for tab in tabs.iter().filter(|tab| split.contains(tab.id)) {
            tab.content.overlay.remove_css_class(SPLIT_INACTIVE);
            self.show_window_buttons(tab, true);
            tab.content.header.sidebar_toggle.set_visible(true);
            tab.content.footer.shortcuts.show_hint_here(true);
            self.stack
                .add_named(&tab.content.overlay, Some(&tab.id.to_string()));
            tab.content.preview.withhold(None);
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

    /// Takes a closing tab out of the split. Four panes become the two that
    /// [`panes::without`] names; `rejoin` shows them once the tab is gone.
    pub(super) fn drop_pane(&self, id: u64) -> Option<panes::Remaining> {
        let remaining = panes::without(&self.shown_panes(), id, self.active.get());
        if self.split_contains(id) {
            self.leave_split();
        }
        remaining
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

    /// Four panes have no direction to flip.
    pub(super) fn flip_split(&self) {
        if let Some(split) = self.split.borrow().as_ref() {
            let next = match split.layout() {
                PaneLayout::SideBySide => gtk::Orientation::Vertical,
                PaneLayout::Stacked => gtk::Orientation::Horizontal,
                PaneLayout::One | PaneLayout::Four => return,
            };
            split.paned.set_orientation(next);
        }
        self.place_window_buttons();
        self.persist_session();
    }

    /// Keeps one set of window buttons and one F1 hint, bottom left.
    fn place_window_buttons(&self) {
        let Some((panes, layout)) = self
            .split
            .borrow()
            .as_ref()
            .map(|split| (split.panes.clone(), split.layout()))
        else {
            return;
        };
        for tab in self.tabs.borrow().iter() {
            if let Some(index) = panes.iter().position(|id| *id == tab.id) {
                self.show_window_buttons(tab, true);
                tab.content
                    .footer
                    .shortcuts
                    .show_hint_here(index == layout.hint_pane());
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

    /// Marks the unfocused panes so their keyboard dispatchers stand down.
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
            if tab.id == active
                && let Some(split) = self.split.borrow().as_ref()
                && let Some(sidebar) = &split.sidebar
            {
                sidebar.show(tab);
            }
        }
    }

    /// Enabled only with two panes, which is also when folder menus offer it.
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
            .and_then(|split| split.other(self.active.get()))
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
}

fn fill(paned: &gtk::Paned, [start, end]: [&impl IsA<gtk::Widget>; 2]) {
    paned.set_start_child(Some(start));
    paned.set_end_child(Some(end));
}

fn withhold_previews(tabs: &[Rc<Tab>]) {
    for tab in tabs {
        let footer = tab.content.footer.shortcuts.clone();
        tab.content.preview.withhold(Some(Rc::new(move || {
            footer.show_feedback(&crate::i18n::tr("Previews are off with four panes"));
        })));
    }
}

/// While split, the split button reads as pressed.
pub(super) fn sync_split_button(button: &gtk::Button, split: bool) {
    if split {
        button.add_css_class("split-on");
    } else {
        button.remove_css_class("split-on");
    }
}
