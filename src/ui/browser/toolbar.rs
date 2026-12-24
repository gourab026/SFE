// SPDX-License-Identifier: MIT

//! What the window's toolbar asks of the pane it acts on.

use super::*;
use crate::model::ViewPreferences;

impl ViewState {
    /// Like `destination_depth` without the hovered column: the pointer is on the toolbar.
    fn toolbar_depth(&self) -> Option<usize> {
        if self.mode.get() != BrowserMode::Columns {
            return self.browser.active_depth();
        }
        let count = self.columns.borrow().len();
        self.focused_column_depth()
            .or_else(|| self.browser.active_depth())
            .filter(|depth| *depth < count)
            .or_else(|| count.checked_sub(1))
    }

    pub(super) fn notify_toolbar(&self) {
        let handler = self.toolbar_handler.borrow().clone();
        if let Some(handler) = handler {
            handler();
        }
    }
}

impl BrowserView {
    /// `handler` may run while the view is borrowed, so it must defer its work.
    pub(in crate::ui) fn connect_toolbar_target_changed(&self, handler: Rc<dyn Fn()>) {
        self.state.toolbar_handler.replace(Some(handler));
    }

    /// False while the Overview stands in for the listing.
    pub(in crate::ui) fn shows_listing(&self) -> bool {
        self.state.toolbar_depth().is_some() && self.state.mode_views.borrow().shows_listing_page()
    }

    pub(in crate::ui) fn toolbar_sorting(&self) -> Option<ViewPreferences> {
        self.state
            .browser
            .column_preferences(self.state.toolbar_depth()?)
    }

    pub(in crate::ui) fn toolbar_sort_menu(&self) -> Option<gtk::PopoverMenu> {
        let depth = self.state.toolbar_depth()?;
        Some(pane_header::sort_popover(
            &self.state.browser,
            depth,
            self.toolbar_sort_rows(),
        ))
    }

    /// The same rows for the quick menu.
    pub(in crate::ui) fn quick_sort_rows(&self) -> Vec<crate::ui::quick_menu::MenuRow> {
        self.state
            .toolbar_depth()
            .map(|depth| {
                pane_header::sort_rows(&self.state.browser, depth, self.toolbar_sort_rows())
            })
            .unwrap_or_default()
    }

    fn toolbar_sort_rows(&self) -> pane_header::SortRows {
        pane_header::SortRows {
            direction: true,
            photos: self.view_mode() == BrowserMode::Icons,
        }
    }

    /// Columns show their own spinner beside the folder name.
    pub(in crate::ui) fn toolbar_shows_loading(&self) -> bool {
        self.view_mode() != BrowserMode::Columns && self.state.mode_views.borrow().pane_is_loading()
    }

    /// The first pane stays, so it is never the answer.
    pub(in crate::ui) fn closable_toolbar_pane(&self) -> Option<usize> {
        let depth = self.state.toolbar_depth()?;
        (self.view_mode() == BrowserMode::Columns && depth > 0).then_some(depth)
    }

    pub(in crate::ui) fn close_pane(&self, depth: usize) {
        if self.view_mode() == BrowserMode::Columns {
            self.state.browser.close_column(depth);
        }
    }

    pub(in crate::ui) fn can_create_entries(&self) -> bool {
        self.shows_listing()
            && self
                .new_entry_parent()
                .is_some_and(|(depth, _)| self.state.accepts_drops_at(depth))
    }

    pub(in crate::ui) fn create_new_file(&self) {
        if let Some((depth, location)) = self.new_entry_parent() {
            self.state.begin_new_entry(depth, location, false);
        }
    }

    #[cfg(test)]
    pub(in crate::ui) fn column_filter_buttons(&self) -> Vec<gtk::ToggleButton> {
        self.state
            .columns
            .borrow()
            .iter()
            .map(|column| column.filter_button.clone())
            .collect()
    }

    pub(in crate::ui) fn icons_thumbnail_controls(&self) -> Option<gtk::Box> {
        self.state.mode_views.borrow().icons_thumbnail_controls()
    }
}
