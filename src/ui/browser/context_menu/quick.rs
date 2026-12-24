// SPDX-License-Identifier: MIT

//! The context menus' commands for the quick menu, without a menu on screen.

use std::rc::Rc;

use super::{ContextTarget, folder_menu::FolderMenuParts, item_menu::ItemMenuParts};
use crate::{
    app::Browser,
    model::FileEntry,
    ui::{browser::BrowserView, preferences::PreferenceManager, quick_menu::MenuRow},
};

/// What the context menus offer for the selection and the folder it is in,
/// as both were when this was read.
pub(in crate::ui) struct QuickActions {
    item: Option<ItemMenuParts>,
    folder: Option<FolderMenuParts>,
    one_file: bool,
}

impl QuickActions {
    /// The selected item's name, or how many are selected.
    pub(in crate::ui) fn selection(&self) -> Option<String> {
        self.item.as_ref().map(ItemMenuParts::heading)
    }

    /// Whether the selection is a single item that is not a folder.
    pub(in crate::ui) fn is_one_file(&self) -> bool {
        self.one_file
    }

    pub(in crate::ui) fn item_rows(&self) -> Vec<MenuRow> {
        self.item
            .as_ref()
            .map(|menu| menu.section().rows())
            .unwrap_or_default()
    }

    pub(in crate::ui) fn folder_rows(&self) -> Vec<MenuRow> {
        self.folder
            .as_ref()
            .map(|menu| menu.section().rows())
            .unwrap_or_default()
    }

    /// Runs `changed` when a row that had to be looked up arrives.
    pub(in crate::ui) fn connect_changed(&self, changed: &Rc<dyn Fn()>) {
        if let Some(item) = &self.item {
            item.connect_applications(changed);
        }
        if let Some(folder) = &self.folder {
            folder.connect_applications(changed);
        }
    }
}

impl BrowserView {
    /// Reads the selection, so call it before the focus leaves the files.
    pub(in crate::ui) fn quick_actions(&self) -> QuickActions {
        let state = &self.state;
        let selected = self.quick_selection();
        let one_file = matches!(selected.as_slice(), [entry] if !entry.is_directory());
        let item = self.quick_target(selected).map(|(depth, target)| {
            let menu = ItemMenuParts::new(state, depth);
            menu.prepare(state, target);
            menu
        });
        let folder = state.browser.active_depth().and_then(|depth| {
            let location = state.browser.location_at(depth)?;
            let menu = FolderMenuParts::new(state, depth, location);
            menu.prepare(state, has_entries(&state.browser, depth));
            Some(menu)
        });
        QuickActions {
            item,
            folder,
            one_file,
        }
    }

    fn quick_target(&self, selected: Vec<FileEntry>) -> Option<(usize, ContextTarget)> {
        let entry = selected.into_iter().next()?;
        let depth = self.focused_listing_depth()?;
        let position = self
            .state
            .browser
            .resolve_entry_at(depth, 0, &entry.location)
            .map(|(position, _)| position);
        Some((depth, (position, entry)))
    }

    /// The default map ignores the cursor a folder opens with; 10xer's commands
    /// act on it.
    fn quick_selection(&self) -> Vec<FileEntry> {
        if self.selected_search_results().is_some() || PreferenceManager::shared().tenxer_mode() {
            return self.command_targets();
        }
        self.state.sync_mode_selection();
        if self.state.browser.selection_is_load_cursor() {
            return Vec::new();
        }
        self.state.browser.selected_entries()
    }
}

fn has_entries(browser: &Browser, depth: usize) -> bool {
    browser
        .column_entry_counts(depth)
        .is_some_and(|counts| counts.total > 0)
}
