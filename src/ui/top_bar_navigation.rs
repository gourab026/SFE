// SPDX-License-Identifier: MIT

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gtk::{glib, prelude::*};

#[derive(Clone)]
pub(super) struct TopBarNavigation {
    header: gtk::Box,
    sidebar: gtk::Widget,
    toggle: gtk::ToggleButton,
    sidebar_entry: Rc<RefCell<Option<glib::WeakRef<gtk::Widget>>>>,
    entered_from_files: Rc<Cell<bool>>,
}

impl TopBarNavigation {
    pub fn new(header: &gtk::Box, sidebar: &gtk::Widget, toggle: &gtk::ToggleButton) -> Self {
        Self {
            header: header.clone(),
            sidebar: sidebar.clone(),
            toggle: toggle.clone(),
            sidebar_entry: Rc::new(RefCell::new(None)),
            entered_from_files: Rc::default(),
        }
    }

    pub fn sidebar_toggle(&self) -> &gtk::ToggleButton {
        &self.toggle
    }

    pub fn focus_first(&self) -> bool {
        self.entered_from_files.set(false);
        self.header.child_focus(gtk::DirectionType::TabForward)
    }

    /// Focuses the first control after the sidebar toggle; `return_to_sidebar` then
    /// leaves the way back to the files.
    pub fn enter_from_files(&self) -> bool {
        let mut next = self.toggle.next_sibling();
        while let Some(control) = next {
            if control.child_focus(gtk::DirectionType::TabForward) {
                self.entered_from_files.set(true);
                return true;
            }
            next = control.next_sibling();
        }
        false
    }

    pub fn has_focus(&self) -> bool {
        self.header
            .root()
            .and_then(|root| root.focus())
            .is_some_and(|focus| {
                focus == *self.header.upcast_ref::<gtk::Widget>() || focus.is_ancestor(&self.header)
            })
    }

    pub fn move_up_from_sidebar(&self) -> bool {
        let Some(focused) = self.sidebar.root().and_then(|root| root.focus()) else {
            return false;
        };
        if focused != self.sidebar && !focused.is_ancestor(&self.sidebar) {
            return false;
        }
        if self.sidebar.child_focus(gtk::DirectionType::Up) {
            return true;
        }
        if self.toggle.grab_focus() {
            self.sidebar_entry.replace(Some(focused.downgrade()));
            self.entered_from_files.set(false);
            return true;
        }
        false
    }

    pub fn move_focus(&self, direction: gtk::DirectionType) -> bool {
        let direction = match direction {
            gtk::DirectionType::Left => gtk::DirectionType::TabBackward,
            gtk::DirectionType::Right => gtk::DirectionType::TabForward,
            _ => return false,
        };
        self.header.child_focus(direction)
    }

    pub fn return_to_sidebar(&self) -> bool {
        if self.entered_from_files.take() || !self.sidebar.is_mapped() {
            return false;
        }
        if self
            .sidebar_entry
            .borrow_mut()
            .take()
            .and_then(|entry| entry.upgrade())
            .is_some_and(|entry| {
                entry.is_mapped() && entry.is_ancestor(&self.sidebar) && entry.grab_focus()
            })
        {
            return true;
        }
        self.sidebar.child_focus(gtk::DirectionType::TabForward)
    }
}

#[cfg(test)]
mod tests;
