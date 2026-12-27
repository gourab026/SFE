// SPDX-License-Identifier: MIT

//! Select by Pattern: selects the files of one folder whose names match, such as `*.pdf`.

use std::rc::Rc;

use gtk::prelude::*;

use super::{BrowserView, ViewState};
use crate::{
    app::name_pattern::NamePattern,
    assets::icons,
    i18n::{count, tr},
    model::Location,
    ui::{
        controls::{ModalLayout, ModalTone, form_entry, form_label, modal_layout_with_tone},
        modal::{
            ModalHost, close_on_escape, dismiss_modal_layer, modal_layer, remember_modal_focus,
            submit_on_enter,
        },
    },
};

/// The folder the dialog was opened for, which may leave the view while it is open.
#[derive(Clone)]
struct Folder {
    depth: usize,
    location: Location,
}

impl BrowserView {
    /// False while search results replace the listing, or without one.
    pub(in crate::ui) fn show_select_by_pattern(&self) -> bool {
        self.focused_listing_depth()
            .is_some_and(|depth| self.state.show_select_by_pattern(depth))
    }

    /// The items a pattern can pick, in the order they are shown.
    fn selectable_positions(&self, folder: &Folder) -> Vec<usize> {
        let browser = &self.state.browser;
        if self.state.shows_search_results()
            || browser.location_at(folder.depth).as_ref() != Some(&folder.location)
        {
            return Vec::new();
        }
        let show_hidden = browser.preferences().show_hidden;
        let order = self.displayed_order(folder.depth);
        browser
            .with_column_entries(folder.depth, |entries| {
                order
                    .unwrap_or_else(|| (0..entries.len()).collect())
                    .into_iter()
                    .filter(|position| {
                        entries
                            .get(*position)
                            .is_some_and(|entry| show_hidden || !entry.is_hidden)
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn matching_positions(&self, folder: &Folder, pattern: &NamePattern) -> Vec<usize> {
        let shown = self.selectable_positions(folder);
        self.state
            .browser
            .with_column_entries(folder.depth, |entries| {
                shown
                    .into_iter()
                    .filter(|position| pattern.matches(&entries[*position].display_name))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn select_matching(&self, folder: &Folder, pattern: &NamePattern) {
        let positions = self.matching_positions(folder, pattern);
        if let Some(first) = positions.first() {
            self.state
                .browser
                .install_pane_fill(folder.depth, &positions, *first);
        }
    }
}

/// Puts the dialog over the window and returns what takes it away again.
fn show_dialog(layout: &ModalLayout, host: ModalHost) -> Rc<dyn Fn()> {
    let ModalHost {
        overlay,
        blurred_root,
    } = host;
    let layer = modal_layer(&layout.content, &overlay, blurred_root.clone(), None);
    remember_modal_focus(&layer, &overlay);
    overlay.add_overlay(&layer);
    let close: Rc<dyn Fn()> = {
        let layer = layer.clone();
        Rc::new(move || dismiss_modal_layer(&layer, &overlay, blurred_root.as_ref()))
    };
    for button in [&layout.close, &layout.cancel] {
        let close = close.clone();
        button.connect_clicked(move |_| close());
    }
    let escape = close.clone();
    close_on_escape(&layer, move || escape());
    close
}

impl ViewState {
    pub(super) fn shows_search_results(&self) -> bool {
        self.filter_target()
            .is_some_and(|target| target.results().is_some())
    }

    pub(super) fn show_select_by_pattern(self: &Rc<Self>, depth: usize) -> bool {
        let Some(location) = self.browser.location_at(depth) else {
            return false;
        };
        let folder = Folder { depth, location };
        if self.shows_search_results() {
            return false;
        }
        let Some(host) = ModalHost::blurred_for(&self.overlay) else {
            return false;
        };
        let layout = modal_layout_with_tone(
            icons::LIST_CHECKS,
            &tr("Select by Pattern"),
            &tr("Use * for any text and ? for one character"),
            &tr("Select"),
            ModalTone::Accent,
        );
        layout.content.add_css_class("select-pattern-dialog");
        let field = form_entry();
        field.set_placeholder_text(Some("*.pdf, *.jpg"));
        crate::ui::accessibility::set_label(&field, &tr("Pattern"));
        let matches = form_label("");
        layout.body.append(&field);
        layout.body.append(&matches);

        let close = show_dialog(&layout, host);

        let state = Rc::downgrade(self);
        let refresh = {
            let (folder, confirm) = (folder.clone(), layout.confirm.clone());
            move |field: &gtk::Entry| {
                let Some(state) = state.upgrade() else {
                    return;
                };
                let found = NamePattern::parse(&field.text())
                    .map(|pattern| BrowserView { state }.matching_positions(&folder, &pattern));
                confirm.set_sensitive(found.as_ref().is_some_and(|found| !found.is_empty()));
                matches.set_text(&found.map_or_else(String::new, |found| match found.len() {
                    0 => tr("No names match"),
                    found => count("matching_items", found),
                }));
            }
        };
        refresh(&field);
        field.connect_changed(refresh);

        let state = Rc::downgrade(self);
        let typed = field.clone();
        layout.confirm.connect_clicked(move |_| {
            let pattern = NamePattern::parse(&typed.text());
            close();
            if let (Some(state), Some(pattern)) = (state.upgrade(), pattern) {
                BrowserView { state }.select_matching(&folder, &pattern);
            }
        });
        submit_on_enter(&layout.body, &layout.confirm);
        field.grab_focus();
        true
    }
}

#[cfg(test)]
mod tests;
