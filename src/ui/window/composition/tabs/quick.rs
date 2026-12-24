// SPDX-License-Identifier: MIT

//! Tab and split commands as window actions, for the quick menu.

use std::rc::Rc;

use gtk::{gio, prelude::*};

use super::{TabWindow, panes::PaneLayout};

type TabCommand = fn(&Rc<TabWindow>);

/// Runs only while the view is split; four panes have no direction.
const SPLIT_ACTIONS: [(&str, TabCommand); 3] = [
    ("split-direction", |tabs| tabs.flip_split()),
    ("split-copy", |tabs| tabs.transfer_to_other_pane(false)),
    ("split-move", |tabs| tabs.transfer_to_other_pane(true)),
];

impl TabWindow {
    pub(super) fn install_quick_actions(self: &Rc<Self>, window: &gtk::ApplicationWindow) {
        let general: [(&str, TabCommand); 2] = [
            ("next-tab", |tabs| tabs.cycle(1)),
            ("split-view", Self::toggle_split),
        ];
        for (name, run) in general.into_iter().chain(SPLIT_ACTIONS) {
            let action = gio::SimpleAction::new(name, None);
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, _| {
                if let Some(state) = weak.upgrade().filter(|state| !state.blocked()) {
                    run(&state);
                }
            });
            window.add_action(&action);
        }
        self.refresh_quick_actions();
    }

    /// Turns off the actions that would do nothing now.
    pub(super) fn refresh_quick_actions(&self) {
        let Some(window) = self.window.upgrade() else {
            return;
        };
        let enable = |name: &str, enabled: bool| {
            if let Some(action) = window
                .lookup_action(name)
                .and_downcast::<gio::SimpleAction>()
            {
                action.set_enabled(enabled);
            }
        };
        enable("next-tab", self.tabs.borrow().len() > 1);
        enable("reopen-tab", !self.closed_tabs.borrow().is_empty());
        let split = self.split.borrow().is_some();
        for (name, _) in SPLIT_ACTIONS {
            let flippable = name != "split-direction" || self.layout() != PaneLayout::Four;
            enable(name, split && flippable);
        }
    }
}
