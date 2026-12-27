// SPDX-License-Identifier: MIT

use std::{path::PathBuf, rc::Rc, time::Duration};

use gtk::{gio, glib, prelude::*};

use super::ViewState;
use crate::{
    i18n::tr,
    model::FileEntry,
    services::wallpaper,
    ui::{modal::show_error_dialog, notice::show_notice},
};

const NOTICE_DURATION: Duration = Duration::from_secs(2);

pub(super) fn can_be_wallpaper(entry: &FileEntry) -> bool {
    !entry.is_directory()
        && entry
            .location
            .native_path()
            .is_some_and(wallpaper::is_wallpaper)
        && wallpaper::is_supported()
}

fn monitors(widget: &impl IsA<gtk::Widget>) -> Vec<String> {
    let monitors = widget.display().monitors();
    monitors
        .iter::<gtk::gdk::Monitor>()
        .flatten()
        .filter_map(|monitor| monitor.connector())
        .map(String::from)
        .collect()
}

impl ViewState {
    pub(super) fn set_as_wallpaper(self: &Rc<Self>, entry: &FileEntry) {
        let Some(picture) = entry.location.native_path().map(PathBuf::from) else {
            return;
        };
        let monitors = monitors(&self.overlay);
        let overlay = self.overlay.downgrade();
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || wallpaper::set(&picture, &monitors))
                .await
                .unwrap_or_else(|_| Err(crate::services::UNEXPECTED_SYSTEM_ERROR.to_owned()));
            let Some(overlay) = overlay.upgrade() else {
                return;
            };
            match result {
                Ok(()) => show_notice(&overlay, None, &tr("Wallpaper changed"), NOTICE_DURATION),
                Err(error) => {
                    show_error_dialog(&overlay, &tr("Unable to set the wallpaper"), &tr(&error));
                }
            }
        });
    }
}
