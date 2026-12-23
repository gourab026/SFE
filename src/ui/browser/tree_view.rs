// SPDX-License-Identifier: MIT

//! Folders that open in place in List view.

use std::rc::Rc;

use super::{BrowserMode, BrowserView, ViewState};
use crate::{app::Browser, ui::preferences::PreferenceManager};

impl ViewState {
    pub(super) fn sync_tree(self: &Rc<Self>) {
        let enabled = PreferenceManager::shared().expand_folders();
        self.browser
            .set_opens_in_place(enabled && self.mode.get() == BrowserMode::List);
    }
}

impl BrowserView {
    pub(super) fn show_tree_toggles(&self) {
        self.state.sync_tree();
        if let Some(depth) = self.state.browser.active_depth() {
            self.state.mode_views.borrow().refresh_tree(depth);
        }
    }

    /// Right opens the focused folder in place and then steps into it; Left closes
    /// it, or goes to the folder the item is in. False when there is nothing to do.
    pub fn step_in_tree(&self, inwards: bool) -> bool {
        if self.selected_search_results().is_some() {
            return false;
        }
        let browser = &self.state.browser;
        let Some((depth, position, _)) = browser.focused_item() else {
            return false;
        };
        let Some(row) = browser.tree_row(depth, position) else {
            return false;
        };
        if row.open == Some(!inwards) {
            browser.toggle_in_place(depth, position);
            return true;
        }
        let target = if inwards {
            first_inside(browser, depth, position)
        } else {
            browser.tree_parent(depth, position)
        };
        let Some(target) = target else {
            return false;
        };
        self.keyboard_navigation();
        browser.select(depth, target);
        browser.focus_active();
        true
    }
}

fn first_inside(browser: &Browser, depth: usize, position: usize) -> Option<usize> {
    let level = browser.tree_row(depth, position)?.level;
    let next = browser.tree_row(depth, position + 1)?;
    (next.level > level).then_some(position + 1)
}

#[cfg(test)]
mod tests;
