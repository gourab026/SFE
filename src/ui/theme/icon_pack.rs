// SPDX-License-Identifier: MIT

//! Applies the chosen interface icon pack: its pinned icons are read into memory and the
//! icons on screen are redrawn. A missing or changed pack keeps the bundled Lucide icons.

use std::rc::Rc;

use crate::{assets::InterfaceIconPack, services::icon_packs};

use super::ThemeManager;

impl ThemeManager {
    /// Startup reads the saved pack before the first window draws, so icons never switch.
    pub(super) fn load_icon_pack_now(&self) {
        crate::assets::set_interface_icon_pack(
            self.preferences
                .interface_icon_pack()
                .as_deref()
                .and_then(load),
        );
    }

    /// Reads the chosen pack again, such as after its files were downloaded.
    pub(crate) fn reload_icon_pack(self: &Rc<Self>) {
        let chosen = self.preferences.interface_icon_pack();
        let weak = Rc::downgrade(self);
        let wanted = chosen.clone();
        super::run_io(
            move || Ok(wanted.as_deref().and_then(load)),
            move |loaded| {
                let Some(manager) = weak.upgrade() else {
                    return;
                };
                // A later choice has its own load on the way.
                if manager.preferences.interface_icon_pack() != chosen {
                    return;
                }
                crate::assets::set_interface_icon_pack(loaded.ok().flatten());
                manager.apply_selected();
            },
        );
    }
}

fn load(id: &str) -> Option<InterfaceIconPack> {
    let pack = icon_packs::pack(id)?;
    let icons = icon_packs::load(pack, &icon_packs::directory());
    (!icons.is_empty()).then(|| InterfaceIconPack {
        id: id.to_owned(),
        icons,
    })
}

#[cfg(test)]
mod tests;
