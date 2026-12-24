// SPDX-License-Identifier: MIT

//! "Copy to pane" and "Move to pane", offered while other panes are in view.

use std::rc::Rc;

use gtk::{gio, prelude::*};

use super::{ActionMenuSection, refresh_presentation};
use crate::{
    assets::icons,
    i18n::tr,
    model::FileEntry,
    ui::browser::{PaneTarget, ViewState},
};

const GROUP: &str = "pane";

pub(super) struct PaneRows {
    holder: gio::Menu,
    pub(super) actions: gio::SimpleActionGroup,
}

impl PaneRows {
    pub(super) fn new(popover: &gtk::PopoverMenu, root: &gio::Menu) -> Self {
        let rows = Self {
            holder: gio::Menu::new(),
            actions: gio::SimpleActionGroup::new(),
        };
        root.append_section(None, &rows.holder);
        popover.insert_action_group(GROUP, Some(&rows.actions));
        rows
    }

    fn clear(&self) {
        self.holder.remove_all();
        for name in self.actions.list_actions() {
            self.actions.remove_action(&name);
        }
    }
}

impl ActionMenuSection {
    /// `removable` says whether the items may leave their folder.
    pub(in crate::ui::browser::context_menu) fn offer_panes(
        &self,
        state: &Rc<ViewState>,
        entries: &[FileEntry],
        removable: bool,
    ) {
        self.panes.clear();
        let targets = state.other_panes();
        if targets.is_empty() || entries.is_empty() {
            return;
        }
        for moving in [false, true] {
            if moving && !removable {
                continue;
            }
            let submenu = gio::Menu::new();
            for target in &targets {
                submenu.append_item(&self.pane_item(state, target, entries, moving));
            }
            let item = gio::MenuItem::new_submenu(Some(&tr(PaneTarget::action(moving))), &submenu);
            item.set_icon(&gio::ThemedIcon::new(if moving {
                icons::FOLDER_INPUT
            } else {
                icons::FOLDER_OUTPUT
            }));
            self.panes.holder.append_item(&item);
        }
        refresh_presentation(&self.popover, &self.navigation);
    }

    fn pane_item(
        &self,
        state: &Rc<ViewState>,
        target: &PaneTarget,
        entries: &[FileEntry],
        moving: bool,
    ) -> gio::MenuItem {
        let verb = if moving { "move" } else { "copy" };
        let name = format!("{verb}-{}", target.id);
        let action = gio::SimpleAction::new(&name, None);
        let (dispatch, state) = (self.dispatch.clone(), Rc::downgrade(state));
        let (id, entries) = (target.id, entries.to_vec());
        action.connect_activate(move |_, _| {
            let (state, entries) = (state.clone(), entries.clone());
            dispatch.defer(move || {
                if let Some(state) = state.upgrade() {
                    state.send_to_pane(entries, id, moving);
                }
            });
        });
        self.panes.actions.add_action(&action);
        gio::MenuItem::new(
            Some(&target.label().replace('_', "__")),
            Some(&format!("{GROUP}.{name}")),
        )
    }
}
