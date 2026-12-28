// SPDX-License-Identifier: MIT

//! Whether a paste fits its destination, asked before it writes anything.

use std::rc::Rc;

use futures_lite::future;
use gio::prelude::*;

use super::{
    TransferSizes, await_cancellable,
    fs_ops::fs,
    mount_profile::MountProfile,
    native_fs::{open_local_parent_directory, os_error_detail},
    native_path, run_blocking,
};
use crate::{
    adapters::volume::Family,
    services::{OperationEvent, PasteRequest, SpaceDecision, SpaceShort},
};

pub(super) struct Room<'a> {
    pub request: &'a PasteRequest,
    pub destination: &'a gio::File,
    pub profile: &'a MountProfile,
    pub sizes: &'a TransferSizes,
    pub crossing: &'a [bool],
    /// Bytes an earlier run of the paste already wrote.
    pub already: u64,
}

/// Fails as cancelled when the user does not want a paste that will not fit.
pub(super) async fn confirm_room(
    room: Room<'_>,
    emit: &Rc<dyn Fn(OperationEvent)>,
    cancellable: &gio::Cancellable,
) -> Result<(), glib::Error> {
    let needed = room.needed();
    if needed == 0 {
        return Ok(());
    }
    let Some(free) = free_bytes(room.destination, cancellable).await else {
        return cancellable.set_error_if_cancelled();
    };
    if needed <= free {
        return Ok(());
    }
    let (decision, answered) = SpaceDecision::channel();
    emit(OperationEvent::SpaceShort {
        request_id: room.request.id,
        short: SpaceShort {
            needed,
            free,
            moving: room.request.move_sources,
            decision,
        },
    });
    let go_on = future::or(async { answered.await.unwrap_or(false) }, async {
        cancellable.future().await;
        false
    })
    .await;
    if !go_on {
        cancellable.cancel();
    }
    cancellable.set_error_if_cancelled()
}

impl Room<'_> {
    /// Items of unknown size are left out, so it is the least that is needed.
    fn needed(&self) -> u64 {
        let shares_blocks = matches!(
            self.profile.family,
            Family::Btrfs | Family::Xfs | Family::Bcachefs
        );
        let free_of_charge = self.request.move_sources || shares_blocks;
        self.sizes
            .sizes
            .iter()
            .zip(self.crossing)
            .filter(|(_, crossing)| **crossing || !free_of_charge)
            .filter_map(|(size, _)| *size)
            .fold(0, u64::saturating_add)
            .saturating_sub(self.already)
    }
}

/// `None` where the filesystem does not say, as some FUSE ones report a size of zero.
async fn free_bytes(destination: &gio::File, cancellable: &gio::Cancellable) -> Option<u64> {
    let Some(path) = native_path(destination) else {
        return remote_free_bytes(destination, cancellable).await;
    };
    run_blocking(move || {
        let folder = open_local_parent_directory(&path).map_err(super::io_error)?;
        let space = fs()
            .stat_vfs(std::os::fd::AsFd::as_fd(&folder))
            .map_err(|error| super::io_error(os_error_detail(error)))?;
        Ok((space.f_blocks > 0).then(|| space.f_bavail.saturating_mul(space.f_frsize)))
    })
    .await
    .ok()
    .flatten()
}

async fn remote_free_bytes(folder: &gio::File, cancellable: &gio::Cancellable) -> Option<u64> {
    let info = await_cancellable(folder, cancellable, |folder, cancellable, result| {
        folder.query_filesystem_info_async(
            "filesystem::size,filesystem::free",
            glib::Priority::DEFAULT,
            Some(cancellable),
            move |output| result.resolve(output),
        );
    })
    .await
    .ok()?;
    let sized = info.attribute_uint64(gio::FILE_ATTRIBUTE_FILESYSTEM_SIZE) > 0;
    (sized && info.has_attribute(gio::FILE_ATTRIBUTE_FILESYSTEM_FREE))
        .then(|| info.attribute_uint64(gio::FILE_ATTRIBUTE_FILESYSTEM_FREE))
}
