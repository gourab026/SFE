// SPDX-License-Identifier: MIT

use gtk::prelude::*;

use super::ActionMenuSection;
use crate::ui::quick_menu::{MenuRow, runnable_rows};

impl ActionMenuSection {
    /// The rows that can run now, without showing the menu.
    pub(in crate::ui::browser::context_menu) fn rows(&self) -> Vec<MenuRow> {
        // Rows follow their buttons by themselves only while the menu is open.
        self._commands.refresh();
        runnable_rows(
            self.root_model.upcast_ref(),
            &vec![
                ("builtin", self._commands.group.clone()),
                ("custom", self.actions.clone()),
                ("template", self.templates.actions.clone()),
                ("project", self.projects.actions.clone()),
                ("pane", self.panes.actions.clone()),
            ],
        )
    }
}
