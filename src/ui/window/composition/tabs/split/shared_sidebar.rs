// SPDX-License-Identifier: MIT

//! Split view shows one sidebar. Two panes keep the first one's in its place;
//! four show the active pane's along their whole height.

use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

use gtk::{glib, prelude::*};

use super::Tab;
use crate::ui::{
    browser::COLUMN_WIDTH,
    window::{MIN_SIDEBAR_WIDTH, SidebarState, sidebar_rail_width, sidebar_split},
};

/// A pane's sidebar, lifted out of it.
pub(super) struct LiftedSidebar {
    pane: glib::WeakRef<gtk::Paned>,
    sidebar: gtk::Widget,
    state: Weak<SidebarState>,
    position: i32,
}

impl LiftedSidebar {
    pub(super) fn lift(tab: &Tab) -> Option<Self> {
        let sidebar = &tab.content.sidebar;
        let pane = sidebar.widget.parent().and_downcast::<gtk::Paned>()?;
        let position = pane.position();
        pane.set_start_child(None::<&gtk::Widget>);
        Some(Self {
            pane: pane.downgrade(),
            sidebar: sidebar.widget.clone(),
            state: Rc::downgrade(&sidebar.state),
            position,
        })
    }

    pub(super) fn restore(self) {
        let Some(pane) = self.pane.upgrade() else {
            return;
        };
        pane.set_start_child(Some(&self.sidebar));
        pane.set_position(self.position);
        // The rail may have been switched meanwhile, which the old position does not know.
        if let Some(state) = self.state.upgrade() {
            state.apply_rail(state.rail.get());
        }
    }
}

pub(super) struct SharedSidebar {
    pub(super) paned: gtk::Paned,
    shown: Rc<RefCell<Weak<SidebarState>>>,
}

impl SharedSidebar {
    /// Puts the sidebar slot beside `panes`; `states` share the width it is dragged to.
    pub(super) fn beside(panes: &gtk::Paned, states: Vec<Weak<SidebarState>>) -> Self {
        let paned = sidebar_split();
        paned.set_end_child(Some(panes));
        paned.set_shrink_end_child(false);
        let shown = Rc::new(RefCell::new(Weak::new()));
        let followed = shown.clone();
        paned.connect_position_notify(move |paned| {
            if let Some(state) = followed.borrow().upgrade() {
                keep_width(paned, &state, &states);
            }
        });
        Self { paned, shown }
    }

    pub(super) fn show(&self, tab: &Tab) {
        let sidebar = &tab.content.sidebar;
        if self.paned.start_child().as_ref() == Some(&sidebar.widget) {
            return;
        }
        self.shown.replace(Weak::new());
        self.paned.set_start_child(Some(&sidebar.widget));
        sidebar.state.apply_rail(sidebar.state.rail.get());
        self.shown.replace(Rc::downgrade(&sidebar.state));
    }

    pub(super) fn release(&self) {
        self.shown.replace(Weak::new());
        self.paned.set_start_child(None::<&gtk::Widget>);
        self.paned.set_end_child(None::<&gtk::Widget>);
    }
}

fn keep_width(paned: &gtk::Paned, state: &SidebarState, states: &[Weak<SidebarState>]) {
    if !paned
        .start_child()
        .is_some_and(|sidebar| sidebar.get_visible())
    {
        return;
    }
    let position = paned.position();
    if state.rail.get() {
        if position != sidebar_rail_width() {
            paned.set_position(sidebar_rail_width());
        }
    } else if position < MIN_SIDEBAR_WIDTH {
        paned.set_position(MIN_SIDEBAR_WIDTH);
    } else if position + COLUMN_WIDTH < paned.width() {
        // A divider pinned by a narrow window is not the user's choice.
        for state in states.iter().filter_map(Weak::upgrade) {
            state.saved_width.set(Some(position));
        }
    }
}
