// SPDX-License-Identifier: MIT

//! Copying and moving from one pane into the folder another one shows.

use std::rc::Rc;

use gtk::prelude::*;

use super::TabWindow;
use crate::{
    assets::icons,
    model::FileEntry,
    ui::{
        accessibility,
        browser::{
            BrowserView, PaneLinks, PaneTarget,
            context_menu::{context_menu_popover, show_context_popover},
            paths::is_trash_location,
        },
        window::sidebar_context_menu::titled_context_option,
    },
};

impl TabWindow {
    /// Lets the file menus of tab `id` name the other panes.
    pub(super) fn link_panes(self: &Rc<Self>, id: u64, browser: &BrowserView) {
        let (targets, send) = (Rc::downgrade(self), Rc::downgrade(self));
        browser.set_pane_links(PaneLinks {
            targets: Box::new(move || {
                targets
                    .upgrade()
                    .map(|state| state.pane_targets(id))
                    .unwrap_or_default()
            }),
            send: Box::new(move |entries, target, moving| {
                if let Some(state) = send.upgrade() {
                    state.send_to_pane((id, target), entries, moving);
                }
            }),
        });
    }

    /// The other panes that show a folder files can go into.
    pub(super) fn pane_targets(&self, from: u64) -> Vec<PaneTarget> {
        let (layout, panes) = (self.layout(), self.shown_panes());
        if !panes.contains(&from) {
            return Vec::new();
        }
        let tabs = self.tabs.borrow();
        panes
            .iter()
            .enumerate()
            .filter(|(_, id)| **id != from)
            .filter_map(|(index, id)| {
                let location = tabs.iter().find(|tab| tab.id == *id)?.location()?;
                (!is_trash_location(&location) && !location.is_collection()).then(|| PaneTarget {
                    id: *id,
                    folder: super::tab_label(Some(&location)),
                    place: layout.place(index),
                })
            })
            .collect()
    }

    pub(super) fn send_to_pane(
        &self,
        (from, to): (u64, u64),
        entries: Vec<FileEntry>,
        moving: bool,
    ) {
        let (source, destination) = {
            let tabs = self.tabs.borrow();
            let find = |id| tabs.iter().find(|tab| tab.id == id).cloned();
            (find(from), find(to).and_then(|tab| tab.location()))
        };
        let (Some(source), Some(destination)) = (source, destination) else {
            return;
        };
        let view = &source.content.browser;
        if let Err(reason) = view.transfer_to_location(entries, destination, moving) {
            source
                .content
                .footer
                .shortcuts
                .show_feedback(&crate::i18n::tr(reason));
        }
    }

    /// Copies or moves the active pane's selection into the other pane's folder,
    /// asking which one while there are several.
    pub(super) fn transfer_to_other_pane(self: &Rc<Self>, moving: bool) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        if gtk::prelude::RootExt::focus(&window).is_some_and(|focus| focus.is::<gtk::Text>()) {
            return;
        }
        let source = self.active_tab();
        let other = {
            let split = self.split.borrow();
            let Some(split) = split.as_ref() else {
                return;
            };
            split.other(source.id)
        };
        match source.content.browser.transfer_targets(moving) {
            Err(reason) => source
                .content
                .footer
                .shortcuts
                .show_feedback(&crate::i18n::tr(reason)),
            Ok(entries) => match other {
                Some(other) => self.send_to_pane((source.id, other), entries, moving),
                None => self.ask_for_pane(source.id, entries, moving),
            },
        }
    }

    fn ask_for_pane(self: &Rc<Self>, from: u64, entries: Vec<FileEntry>, moving: bool) {
        let targets = self.pane_targets(from);
        if targets.is_empty() {
            return;
        }
        let content = accessibility::menu_box();
        content.add_css_class("folder-context-menu");
        let heading = gtk::Label::new(Some(&crate::i18n::tr(PaneTarget::action(moving))));
        heading.add_css_class("menu-heading");
        heading.set_xalign(0.0);
        content.append(&heading);
        let (popover, scroll) = context_menu_popover(&content);
        popover.add_css_class("folder-context-popover");
        popover.connect_closed(|popover| popover.unparent());
        let mut first = None;
        for target in targets {
            let icon = if moving {
                icons::FOLDER_INPUT
            } else {
                icons::FOLDER_OUTPUT
            };
            let row = titled_context_option(icon, &target.label(), false);
            let (weak, menu) = (Rc::downgrade(self), popover.downgrade());
            let entries = entries.clone();
            row.connect_clicked(move |_| {
                if let Some(menu) = menu.upgrade() {
                    menu.popdown();
                }
                if let Some(state) = weak.upgrade() {
                    state.send_to_pane((from, target.id), entries.clone(), moving);
                }
            });
            content.append(&row);
            first.get_or_insert(row);
        }
        let anchor = self.active_browser().widget();
        let middle = f64::from(anchor.width()) / 2.0;
        show_context_popover(&popover, &scroll, &anchor, middle, 0.0);
        if let Some(first) = first {
            first.grab_focus();
        }
    }
}
