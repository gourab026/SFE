// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn what_one_mount_can_do_is_remembered_by_its_host() {
    for (uri, location) in [
        ("mtp://Phone/Card/a.txt", "mtp://Phone"),
        ("sftp://user@host:22/home/a.txt", "sftp://user@host:22"),
        ("onedrive://account", "onedrive://account"),
        ("file:///tmp/a.txt", "file://"),
    ] {
        assert_eq!(location_of(uri), location);
    }
}
