// SPDX-License-Identifier: MIT

use std::{error::Error, fs, os::unix::fs::symlink};

use super::*;

#[test]
fn pendrives_cards_and_encrypted_volumes_on_them_are_removable() -> Result<(), Box<dyn Error>> {
    let root = tempfile::tempdir()?;
    let disk = |path: &str, files: &[(&str, &str)]| -> Result<PathBuf, Box<dyn Error>> {
        let disk = root.path().join(path);
        fs::create_dir_all(disk.join("part1"))?;
        for (name, value) in files {
            let file = disk.join(name);
            fs::create_dir_all(file.parent().ok_or("a parent")?)?;
            fs::write(file, format!("{value}\n"))?;
        }
        Ok(disk)
    };
    let usb = disk("pci0/usb2/2-1/host6/block/sdb", &[("removable", "0")])?;
    let flagged = disk("pci0/ata1/block/sdc", &[("removable", "1")])?;
    let card = disk(
        "pci0/mmc0/block/mmcblk0",
        &[("removable", "0"), ("device/type", "SD")],
    )?;
    let soldered = disk(
        "pci0/mmc1/block/mmcblk1",
        &[("removable", "0"), ("device/type", "MMC")],
    )?;
    let internal = disk("pci0/nvme/block/nvme0n1", &[("removable", "0")])?;
    let mapped = |name: &str, beneath: &Path| -> Result<PathBuf, Box<dyn Error>> {
        let mapped = root.path().join("virtual/block").join(name);
        fs::create_dir_all(mapped.join("slaves"))?;
        symlink(beneath, mapped.join("slaves/beneath"))?;
        Ok(mapped)
    };

    for (case, node, removable) in [
        ("a USB disk's partition", usb.join("part1"), true),
        (
            "a removable medium's partition",
            flagged.join("part1"),
            true,
        ),
        ("a memory card", card.join("part1"), true),
        ("built-in flash storage", soldered.join("part1"), false),
        ("an internal disk", internal.join("part1"), false),
        (
            "encrypted on USB",
            mapped("dm-0", &usb.join("part1"))?,
            true,
        ),
        ("encrypted internally", mapped("dm-1", &internal)?, false),
        ("no such device", root.path().join("gone"), false),
    ] {
        assert_eq!(
            node_is_removable(&node, &mut HashSet::new()),
            removable,
            "{case}"
        );
    }
    Ok(())
}

#[test]
fn only_a_drive_the_kernel_forgot_is_gone() -> Result<(), Box<dyn Error>> {
    let devices = tempfile::tempdir()?;
    fs::write(devices.path().join("8:17"), "")?;
    let missing = devices.path().join("missing");
    for (case, devices, device, gone) in [
        ("a connected drive", devices.path(), (8, 17), false),
        ("a drive that was pulled out", devices.path(), (8, 33), true),
        ("no device of its own", devices.path(), (0, 42), false),
        (
            "nothing lists the drives",
            missing.as_path(),
            (8, 33),
            false,
        ),
    ] {
        let device = rustix::fs::makedev(device.0, device.1);
        assert_eq!(is_forgotten(devices, device), gone, "{case}");
    }
    Ok(())
}
