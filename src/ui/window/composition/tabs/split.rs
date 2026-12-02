// SPDX-License-Identifier: MIT
//! Split view: two tabs shown side by side or stacked, each a full browser
//! with its own preview. The focused half is the active tab; the other half
//! keeps rendering but takes no keys until it is clicked.

use std::rc::Rc;

use gtk::{glib, prelude::*};

use super::{Tab, TabWindow};
use crate::ui::window::keyboard::SPLIT_INACTIVE;

const SPLIT_PAGE: &str = "split";

pub(super) struct Split {
    paned: gtk::Paned,
    start: u64,
    end: u64,
    clicks: Vec<(glib::WeakRef<gtk::Widget>, gtk::GestureClick)>,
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
    }

    /// Opens the current folder in a new tab beside the active one.
    fn enter_split(self: &Rc<Self>) {
        let first = self.active_tab();
        self.add(first.location());
        let second = self.active_tab();
        if second.id == first.id {
            return;
        }
        self.stack.remove(&first.content.overlay);
        self.stack.remove(&second.content.overlay);
        let paned = gtk::Paned::new(gtk::Orientation::Horizontal);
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
        let clicks = [&first, &second]
            .into_iter()
            .map(|tab| self.activate_on_click(tab))
            .collect();
        *self.split.borrow_mut() = Some(Split {
            paned,
            start: first.id,
            end: second.id,
            clicks,
        });
        self.mark_split_panes();
        self.share_presence();
        second.content.browser.browser().focus_active();
    }

    /// Returns both halves to ordinary tabs, keeping the active one in view.
    pub(super) fn leave_split(&self) {
        let Some(split) = self.split.borrow_mut().take() else {
            return;
        };
        for (widget, click) in &split.clicks {
            if let Some(widget) = widget.upgrade() {
                widget.remove_controller(click);
            }
        }
        split.paned.set_start_child(None::<&gtk::Widget>);
        split.paned.set_end_child(None::<&gtk::Widget>);
        self.stack.remove(&split.paned);
        let tabs = self.tabs.borrow().clone();
        for tab in tabs.iter().filter(|tab| split.contains(tab.id)) {
            tab.content.overlay.remove_css_class(SPLIT_INACTIVE);
            self.stack
                .add_named(&tab.content.overlay, Some(&tab.id.to_string()));
        }
        if let Some(active) = tabs.iter().find(|tab| tab.id == self.active.get()) {
            self.stack.set_visible_child(&active.content.overlay);
        }
        self.share_presence();
    }

    pub(super) fn flip_split(&self) {
        if let Some(split) = self.split.borrow().as_ref() {
            let next = match split.paned.orientation() {
                gtk::Orientation::Horizontal => gtk::Orientation::Vertical,
                _ => gtk::Orientation::Horizontal,
            };
            split.paned.set_orientation(next);
        }
    }

    /// Marks the unfocused half so its keyboard dispatcher stands down.
    pub(super) fn mark_split_panes(&self) {
        let active = self.active.get();
        for tab in self.tabs.borrow().iter() {
            let inactive = self.split_contains(tab.id) && tab.id != active;
            if inactive {
                tab.content.overlay.add_css_class(SPLIT_INACTIVE);
            } else {
                tab.content.overlay.remove_css_class(SPLIT_INACTIVE);
            }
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
