// SPDX-License-Identifier: MIT

use std::fs;

use image::{GrayImage, Luma, imageops::FilterType};

use super::*;

/// A landscape whose hills depend on `seed`.
fn landscape(seed: u32) -> DynamicImage {
    DynamicImage::ImageLuma8(GrayImage::from_fn(256, 192, |x, y| {
        let wave = |step: u32| {
            (f64::from(x) / f64::from(17 + seed * 13 + step * 29) + f64::from(seed * step)).sin()
        };
        let hill = 96.0 + 40.0 * wave(1) + 24.0 * wave(2);
        let light = if f64::from(y) > hill { 60.0 } else { 190.0 };
        Luma([(light + 30.0 * wave(3)) as u8])
    }))
}

fn save(root: &Path, name: &str, picture: &DynamicImage) {
    let mut png = Vec::new();
    picture
        .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
        .expect("encode");
    fs::write(root.join(name), png).expect("photo");
}

fn scan_here(root: &Path) -> Report {
    scan_with(
        root,
        &AtomicBool::new(false),
        &|photo| fs::read(&photo.path).ok(),
        &mut |_| {},
    )
    .expect("not cancelled")
}

#[test]
fn edited_and_smaller_copies_group_and_other_or_plain_pictures_do_not() {
    let folder = tempfile::tempdir().expect("folder");
    let root = folder.path();
    let first = landscape(1);
    save(root, "beach.png", &first);
    save(root, "beach-bright.png", &first.brighten(25));
    save(
        root,
        "beach-small.png",
        &first.resize(128, 96, FilterType::Triangle),
    );
    save(root, "forest.png", &landscape(2));
    save(root, "harbour.png", &landscape(5));
    let plain = |value| DynamicImage::ImageLuma8(GrayImage::from_pixel(64, 64, Luma([value])));
    save(root, "white.png", &plain(255));
    save(root, "black.png", &plain(0));
    fs::write(root.join("notes.txt"), "beach").expect("file");
    fs::write(root.join("broken.png"), "not a picture").expect("file");

    let report = scan_here(root);
    let mut names: Vec<Vec<String>> = report
        .groups
        .iter()
        .map(|photos| {
            photos
                .iter()
                .filter_map(|photo| Some(photo.path.file_name()?.to_string_lossy().into_owned()))
                .collect()
        })
        .collect();
    for names in &mut names {
        names.sort();
    }
    assert_eq!(
        names,
        [["beach-bright.png", "beach-small.png", "beach.png"]]
    );
    assert_eq!(report.unreadable, 1);
}

#[test]
fn a_cancelled_scan_reports_nothing() {
    let folder = tempfile::tempdir().expect("folder");
    save(folder.path(), "beach.png", &landscape(1));
    let cancel = AtomicBool::new(false);
    let report = scan_with(
        folder.path(),
        &cancel,
        &|photo| {
            cancel.store(true, Ordering::Relaxed);
            fs::read(&photo.path).ok()
        },
        &mut |_| {},
    );
    assert!(report.is_none());
}
