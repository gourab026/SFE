// SPDX-License-Identifier: MIT

//! The rows of the right-click menus the user can leave out. Open and Move to Trash
//! always stay, and every command keeps its shortcut.

use std::cell::RefCell;

use gtk::{glib, prelude::*};

use crate::ui::preferences::PreferenceManager;

/// The label of a row, which is also how the choice is stored.
pub(in crate::ui) type RowName = &'static str;

pub(in crate::ui) const CHOOSABLE: [RowName; 43] = [
    "Open With…",
    "Quick preview",
    "Open in Terminal",
    "Open in…",
    "Cut",
    "Copy",
    "Paste",
    "Paste as Link",
    "Rename",
    "Move to…",
    "Copy to…",
    "Compress…",
    "Compare Files",
    "Compare Folders",
    "Copy path",
    "Properties",
    "New Folder",
    "New File",
    "Find Duplicates…",
    "Disk Usage…",
    "Select All",
    "Select by Pattern…",
    "Refresh",
    "Undo History…",
    "Add to Shelf",
    "New Folder with Selection",
    "Duplicate",
    "Create Link",
    "Copy name",
    "Pin to sidebar",
    "Colour tag",
    "Customize…",
    "Share on Network…",
    "History…",
    "Check File Types…",
    "What's using this?",
    "Previous Versions…",
    "Keep for 7 days",
    "Rotate Left",
    "Rotate Right",
    "Set as Wallpaper",
    "Print…",
    "Recognize Text…",
];

/// The rows a menu left out, so its next opening starts from all of them.
#[derive(Default)]
pub(in crate::ui) struct LeftOut {
    rows: RefCell<Vec<glib::WeakRef<gtk::Widget>>>,
}

impl LeftOut {
    pub(in crate::ui) fn restore(&self) {
        for row in self.rows.take() {
            if let Some(row) = row.upgrade() {
                row.set_visible(true);
            }
        }
    }

    /// Hides the unwanted ones of `rows`, once the menu decided what it offers.
    pub(in crate::ui) fn hide(&self, rows: &[(RowName, &gtk::Widget)]) {
        let unwanted = PreferenceManager::shared().hidden_menu_rows();
        if unwanted.is_empty() {
            return;
        }
        for (name, row) in rows {
            debug_assert!(CHOOSABLE.contains(name), "{name} can't be chosen");
            if row.get_visible() && unwanted.iter().any(|unwanted| unwanted == name) {
                row.set_visible(false);
                self.rows.borrow_mut().push(row.downgrade());
            }
        }
    }
}
