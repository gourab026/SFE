// SPDX-License-Identifier: MIT

use super::*;

fn png(width: u32, height: u32, color: [u8; 4]) -> Vec<u8> {
    let mut bytes = io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(width, height, image::Rgba(color))
        .write_to(&mut bytes, image::ImageFormat::Png)
        .expect("fixture PNG");
    bytes.into_inner()
}

#[test]
fn the_best_named_cover_wins_and_other_files_are_ignored() {
    let folder = tempfile::tempdir().expect("folder");
    let find = || {
        find_cover(folder.path())
            .and_then(|path| Some(path.file_name()?.to_string_lossy().into_owned()))
    };
    for (created, expected) in [
        ("holiday.jpg", None),
        ("cover.txt", None),
        ("Album.PNG", Some("Album.PNG")),
        ("Folder.jpg", Some("Folder.jpg")),
        ("cover.webp", Some("cover.webp")),
    ] {
        fs::write(folder.path().join(created), b"x").expect("fixture");
        assert_eq!(find().as_deref(), expected, "after {created}");
    }
    fs::remove_file(folder.path().join("cover.webp")).expect("remove cover");
    fs::create_dir(folder.path().join("cover.png")).expect("folder named like a cover");
    assert_eq!(find().as_deref(), Some("Folder.jpg"));
}

#[test]
fn kept_pictures_are_shared_by_content_and_pruned_once_unused() {
    let root = tempfile::tempdir().expect("picture folder");
    let root = root.path().join("folder-pictures");
    let used = keep(&root, &png(4, 4, [255, 0, 0, 255])).expect("kept");
    assert_eq!(
        keep(&root, &png(4, 4, [255, 0, 0, 255])).expect("again"),
        used
    );
    let unused = keep(&root, &png(4, 4, [0, 255, 0, 255])).expect("unused");
    let recent = keep(&root, &png(4, 4, [0, 0, 255, 255])).expect("recent");
    let saved = format!("picture:{used}");
    assert!(crate::model::FolderSymbol::parse(&saved).is_some());

    let old = SystemTime::now() - UNUSED_GRACE * 2;
    for id in [&used, &unused] {
        fs::File::options()
            .write(true)
            .open(file(&root, id))
            .and_then(|picture| picture.set_modified(old))
            .expect("age the picture");
    }
    prune(&root, &HashSet::from([used.clone()]));
    let left = |id: &str| file(&root, id).exists();
    assert_eq!(
        (left(&used), left(&unused), left(&recent)),
        (true, false, true)
    );
}

#[test]
fn decoding_premultiplies_and_refuses_oversized_or_broken_files() {
    let pixels = decode(&png(3, 2, [255, 0, 0, 128])).expect("decoded");
    assert_eq!((pixels.width, pixels.height), (3, 2));
    assert_eq!(pixels.data[..4], 0x8080_0000_u32.to_ne_bytes());
    assert!(decode(&png(MAX_EDGE + 1, 1, [0; 4])).is_none());
    assert!(decode(b"not a picture").is_none());
}
