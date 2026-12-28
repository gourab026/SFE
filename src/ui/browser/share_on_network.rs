// SPDX-License-Identifier: MIT

//! Share on Network: lets other computers and phones open a folder through Samba.

mod view;

use std::rc::Rc;

use gtk::prelude::*;

use super::ViewState;
use crate::{
    assets::icons,
    i18n::tr,
    model::FileEntry,
    ui::{
        controls::{ModalTone, modal_layout_with_tone},
        modal::{ModalHost, show_dialog_then, submit_on_enter},
        preferences::PreferenceManager,
    },
};

use view::ShareView;

/// The row in Settings where sharing is turned on and its password set.
const SETTING: &str = "share-on-network";

/// Whether the menu of `entry` has the row. Nothing is looked up, so the menu opens at once.
pub(super) fn is_offered(entry: &FileEntry) -> bool {
    entry.is_directory()
        && !crate::host::is_flatpak()
        && entry.location.native_path().is_some()
        && PreferenceManager::shared().share_on_network()
}

impl ViewState {
    pub(super) fn show_share_on_network(self: &Rc<Self>, entry: &FileEntry) {
        let Some(folder) = entry.location.native_path() else {
            return;
        };
        let Some(host) = ModalHost::blurred_for(&self.overlay) else {
            return;
        };
        let layout = modal_layout_with_tone(
            icons::NETWORK,
            &tr("Share on Network"),
            &entry.display_name,
            &tr("Share"),
            ModalTone::Accent,
        );
        let close = show_dialog_then(&layout, host);
        let view = ShareView::new(&layout, folder.to_owned());
        submit_on_enter(&layout.body, &layout.confirm);

        let overlay = self.overlay.downgrade();
        let confirmed = view.clone();
        layout.confirm.connect_clicked(move |_| {
            if !confirmed.needs_settings() {
                confirmed.submit();
                return;
            }
            let overlay = overlay.clone();
            close(Box::new(move || {
                if let Some(overlay) = overlay.upgrade() {
                    let _ = overlay.activate_action("win.settings-at", Some(&SETTING.to_variant()));
                }
            }));
        });
        view.look();
    }
}
