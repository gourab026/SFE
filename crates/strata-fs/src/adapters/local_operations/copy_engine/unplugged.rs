// SPDX-License-Identifier: MIT

//! Tells a drive that was pulled out from a file that can't be read. Both fail the same way,
//! but only the first ends the copy, which can go on once the drive is back.

use super::*;

impl Copy {
    /// Notes a folder on a drive the copy cannot do without.
    pub(super) fn needs(&self, folder: &Arc<OwnedFd>) {
        lock(&self.drives).push(folder.clone());
    }

    pub(super) fn if_unplugged(&self, error: glib::Error) -> glib::Error {
        if was_cancelled(&error) || ends_transfer(&error) || !self.lost_a_drive() {
            return error;
        }
        glib::Error::new(gio::IOErrorEnum::NotConnected, error.message())
    }

    fn lost_a_drive(&self) -> bool {
        lock(&self.drives)
            .iter()
            .any(|folder| self.fs.unplugged(folder.as_fd()))
    }
}
