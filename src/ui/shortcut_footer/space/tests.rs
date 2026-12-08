// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn a_drive_is_read_again_only_after_a_while_or_for_another_folder() {
    let home = Path::new("/home/me");
    let mut query = SpaceQuery::default();
    assert!(query.due(home, 0), "first look");
    query = SpaceQuery {
        path: Some(home.to_owned()),
        at: 100,
        running: false,
    };
    assert!(!query.due(home, 100 + REFRESH_MICROS - 1));
    assert!(query.due(home, 100 + REFRESH_MICROS));
    assert!(query.due(Path::new("/media/usb"), 101), "another folder");
    query.running = true;
    assert!(
        !query.due(home, 100 + REFRESH_MICROS),
        "one read of a folder at a time"
    );
    assert!(
        query.due(Path::new("/media/usb"), 101),
        "a slow read never holds up another folder"
    );
}

#[test]
fn network_folders_are_not_measured() {
    let gvfs = glib::user_runtime_dir().join("gvfs/sftp:host=example");
    assert!(is_network_mount(&gvfs));
    assert!(!is_network_mount(Path::new("/media/usb")));
}

#[test]
fn free_space_reads_naturally() {
    assert_eq!(free_space_text(43_000_000_000), "43 GB free");
}
