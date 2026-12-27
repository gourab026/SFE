// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn mounted_usage_does_not_require_directory_read_permission() {
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir().expect("mounted usage fixture");
    std::fs::set_permissions(root.path(), std::fs::Permissions::from_mode(0o111))
        .expect("search-only directory");
    let usage = usage_for_path(root.path());
    std::fs::set_permissions(root.path(), std::fs::Permissions::from_mode(0o700))
        .expect("restore fixture permissions");
    let (total, available) = usage.expect("filesystem usage without directory enumeration");
    assert!(total > 0);
    assert!(available <= total);
}

#[test]
fn a_read_only_disc_is_not_a_full_drive() {
    let stat = rustix::fs::statvfs("/").expect("root filesystem");
    let writable = stat.f_flag.difference(StatVfsMountFlags::RDONLY);
    let read_only = stat.f_flag.union(StatVfsMountFlags::RDONLY);
    for (case, f_flag, f_bavail, reports) in [
        ("disc", read_only, 0, false),
        ("read-only drive", read_only, 5, true),
        ("full drive", writable, 0, true),
    ] {
        let stat = StatVfs {
            f_blocks: 10,
            f_bavail,
            f_flag,
            ..stat
        };
        assert_eq!(usage(&stat).is_some(), reports, "{case}");
    }
}
