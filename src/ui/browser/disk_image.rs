// SPDX-License-Identifier: MIT

//! Mount for disc images in the context menu.

use std::rc::Rc;

use super::{ViewState, show_error_dialog};
use crate::{
    model::{FileEntry, Location},
    services::{
        ArchiveFormat,
        disk_image::{MountImageError, mount_disk_image},
    },
};

pub(super) fn can_mount(entry: &FileEntry) -> bool {
    ArchiveFormat::for_entry(entry) == Some(ArchiveFormat::Iso)
}

impl ViewState {
    /// Mounts the image read-only and opens it. It then appears under Devices.
    pub(super) fn mount_disk_image(self: &Rc<Self>, entry: &FileEntry) {
        let Some(image) = entry.location.native_path().map(|path| path.to_path_buf()) else {
            return;
        };
        let state = Rc::downgrade(self);
        gtk::glib::spawn_future_local(async move {
            let mounted = gtk::gio::spawn_blocking(move || mount_disk_image(&image)).await;
            let Some(state) = state.upgrade() else {
                return;
            };
            let detail = match mounted {
                Ok(Ok(folder)) => return state.browser.navigate(Location::local(folder)),
                Ok(Err(error)) => failure_detail(error),
                Err(_) => Some(crate::i18n::tr("The operation could not be completed")),
            };
            if let Some(detail) = detail {
                show_error_dialog(
                    &state.overlay,
                    &crate::i18n::tr("Unable to mount the disc image"),
                    &detail,
                );
            }
        });
    }
}

/// Nothing to say when the user closed the password prompt.
fn failure_detail(error: MountImageError) -> Option<String> {
    match error {
        MountImageError::Dismissed => None,
        MountImageError::Unavailable => Some(crate::i18n::tr(
            "UDisks2 isn't available, so drives can't be mounted, formatted or unlocked.",
        )),
        MountImageError::NoFilesystem => Some(crate::i18n::tr(
            "There is no file system in this disc image that can be opened.",
        )),
        MountImageError::Failed(message) => Some(message),
    }
}
