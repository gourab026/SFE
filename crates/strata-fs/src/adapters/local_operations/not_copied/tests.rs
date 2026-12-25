// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn only_a_full_or_missing_drive_ends_a_transfer() {
    for (kind, ends) in [
        (gio::IOErrorEnum::NoSpace, true),
        (gio::IOErrorEnum::NotConnected, true),
        (gio::IOErrorEnum::NotMounted, true),
        (gio::IOErrorEnum::TimedOut, true),
        (gio::IOErrorEnum::PermissionDenied, false),
        (gio::IOErrorEnum::NotFound, false),
        (gio::IOErrorEnum::Failed, false),
        (gio::IOErrorEnum::Cancelled, false),
    ] {
        assert_eq!(ends_transfer(&glib::Error::new(kind, "")), ends, "{kind:?}");
    }
}
