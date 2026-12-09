// SPDX-License-Identifier: MIT

use std::path::{Path, PathBuf};

use super::separate_mount_root;

fn devices(path: &Path) -> Option<u64> {
    match path.to_str()? {
        "/" | "/srv" => Some(1),
        "/home" | "/home/ana" | "/home/ana/work" => Some(2),
        "/mnt/data/ana" => Some(3),
        _ => None,
    }
}

#[test]
fn a_home_on_its_own_partition_is_found_at_its_mount_point() {
    assert_eq!(
        separate_mount_root(Path::new("/home/ana"), devices),
        Some(PathBuf::from("/home"))
    );
    assert_eq!(
        separate_mount_root(Path::new("/home/ana/work"), devices),
        Some(PathBuf::from("/home"))
    );
}

#[test]
fn a_home_on_the_root_filesystem_or_unreadable_has_no_drive_of_its_own() {
    assert_eq!(separate_mount_root(Path::new("/srv"), devices), None);
    assert_eq!(separate_mount_root(Path::new("/missing"), devices), None);
}

#[test]
fn an_unreadable_parent_stops_the_walk_at_the_last_known_folder() {
    assert_eq!(
        separate_mount_root(Path::new("/mnt/data/ana"), devices),
        Some(PathBuf::from("/mnt/data/ana"))
    );
}
