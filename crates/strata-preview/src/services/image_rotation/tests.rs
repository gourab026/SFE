// SPDX-License-Identifier: MIT

use std::io::Cursor;

use image::metadata::Orientation;

use super::{exif, *};

/// A TIFF block with one entry before and one after where an orientation belongs, and a
/// maker's note at the end that nothing may move.
fn tiff(little: bool, orientation: Option<u16>) -> Vec<u8> {
    let short = |value: u16| {
        if little {
            value.to_le_bytes()
        } else {
            value.to_be_bytes()
        }
    };
    let long = |value: u32| {
        if little {
            value.to_le_bytes()
        } else {
            value.to_be_bytes()
        }
    };
    let entry = |tag: u16, value: u16| {
        let mut entry = Vec::new();
        entry.extend(short(tag));
        entry.extend(short(3));
        entry.extend(long(1));
        entry.extend(short(value));
        entry.extend([0, 0]);
        entry
    };
    let mut entries = vec![entry(0x0100, 640)];
    entries.extend(orientation.map(|value| entry(0x0112, value)));
    entries.push(entry(0x0128, 2));
    let mut block = if little {
        b"II*\0".to_vec()
    } else {
        b"MM\0*".to_vec()
    };
    block.extend(long(8));
    block.extend(short(entries.len() as u16));
    block.extend(entries.concat());
    block.extend(long(0));
    block.extend(b"maker's note");
    block
}

fn segment(marker: u8, data: &[u8]) -> Vec<u8> {
    let mut segment = vec![0xff, marker];
    segment.extend((data.len() as u16 + 2).to_be_bytes());
    segment.extend(data);
    segment
}

const PICTURE_DATA: &[u8] = b"\xff\xda\0\x02scan data \xff\xe1 is not a segment \xff\xd9";

fn jpeg(tiff: Option<&[u8]>) -> Vec<u8> {
    let mut jpeg = vec![0xff, 0xd8];
    jpeg.extend(segment(0xe0, b"JFIF\0rest"));
    if let Some(tiff) = tiff {
        jpeg.extend(segment(0xe1, b"http://ns.adobe.com/xap/1.0/\0<x/>"));
        jpeg.extend(segment(0xe1, &[b"Exif\0\0", tiff].concat()));
    }
    jpeg.extend(segment(0xdb, &[7; 65]));
    jpeg.extend(PICTURE_DATA);
    jpeg
}

fn splice(file: &[u8], turn: Turn) -> Vec<u8> {
    match jpeg::rotate(&mut Cursor::new(file), turn).expect("rotated") {
        Rotated::Splice {
            offset,
            replaced,
            bytes,
        } => {
            let at = offset as usize;
            [&file[..at], &bytes, &file[at + replaced as usize..]].concat()
        }
        Rotated::Whole(_) => panic!("a JPEG is never encoded again"),
    }
}

fn exif_of(jpeg: &[u8]) -> &[u8] {
    let at = jpeg
        .windows(6)
        .position(|window| window == b"Exif\0\0")
        .expect("EXIF");
    let len = usize::from(u16::from_be_bytes([jpeg[at - 2], jpeg[at - 1]]));
    &jpeg[at + 6..at - 2 + len]
}

fn shown(jpeg: &[u8]) -> Option<u8> {
    Orientation::from_exif_chunk(exif_of(jpeg)).map(Orientation::to_exif)
}

/// The turned picture has to look like the pixels of the old one turned.
#[test]
fn every_orientation_turns_the_way_its_pixels_do() {
    let picture = image::DynamicImage::ImageLuma8(
        image::GrayImage::from_raw(3, 2, vec![1, 2, 3, 4, 5, 6]).expect("pixels"),
    );
    let seen = |orientation: u16| {
        let mut picture = picture.clone();
        picture.apply_orientation(Orientation::from_exif(orientation as u8).expect("known"));
        picture
    };
    for orientation in 1..=8 {
        for (turn, expected) in [
            (Turn::Right, seen(orientation).rotate90()),
            (Turn::Left, seen(orientation).rotate270()),
        ] {
            let turned = exif::turned(orientation, turn);
            assert_eq!(seen(turned), expected, "{orientation} {turn:?}");
            assert_eq!(exif::turned(turned, turn.opposite()), orientation);
        }
    }
}

#[test]
fn a_known_orientation_changes_two_bytes_and_nothing_else() {
    for little in [true, false] {
        let before = jpeg(Some(&tiff(little, Some(6))));
        let after = splice(&before, Turn::Right);
        assert_eq!(shown(&after), Some(3));
        assert_eq!(after.len(), before.len());
        let changed = before.iter().zip(&after).filter(|(a, b)| a != b).count();
        assert_eq!(changed, 1, "one of the two bytes was already zero");
        assert_eq!(splice(&after, Turn::Left), before);
    }
}

#[test]
fn an_orientation_is_added_without_moving_the_rest_of_the_exif() {
    for little in [true, false] {
        let block = tiff(little, None);
        let before = jpeg(Some(&block));
        let after = splice(&before, Turn::Left);
        assert_eq!(shown(&after), Some(8));
        // Only the pointer to the first directory differs in what was there before.
        let kept = &exif_of(&after)[..block.len()];
        assert_eq!((&kept[..4], &kept[8..]), (&block[..4], &block[8..]));
        assert!(after.ends_with(PICTURE_DATA));
        assert_eq!(shown(&splice(&after, Turn::Right)), Some(1));
    }
}

#[test]
fn a_picture_without_exif_gets_one_behind_its_jfif_header() {
    let after = splice(&jpeg(None), Turn::Right);
    assert_eq!(shown(&after), Some(6));
    let header = [vec![0xff, 0xd8], segment(0xe0, b"JFIF\0rest")].concat();
    assert!(after.starts_with(&header));
    assert_eq!(after[header.len()..][..2], [0xff, 0xe1]);
    assert!(after.ends_with(PICTURE_DATA));
}

#[test]
fn damaged_or_full_pictures_are_refused() {
    let mut endless = tiff(true, None);
    endless[8..10].copy_from_slice(&u16::MAX.to_le_bytes());
    let mut outside = tiff(true, None);
    outside[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
    let mut full = tiff(true, None);
    full.resize(65_000 + 500, 0);
    for (name, picture) in [
        ("cut short", jpeg(None)[..12].to_vec()),
        ("no segments", b"\xff\xd8not a segment".to_vec()),
        ("too many entries", jpeg(Some(&endless))),
        ("directory outside", jpeg(Some(&outside))),
        ("not TIFF", jpeg(Some(b"garbage"))),
        ("no room", jpeg(Some(&full))),
    ] {
        for turn in [Turn::Left, Turn::Right] {
            assert!(
                jpeg::rotate(&mut Cursor::new(&picture), turn).is_err(),
                "{name}"
            );
        }
    }
}

#[test]
fn only_pictures_that_lose_nothing_are_offered() {
    for (name, offered) in [
        ("a.jpg", true),
        ("a.JPEG", true),
        ("a.jpe", true),
        ("a.png", true),
        ("a.webp", false),
        ("a.gif", false),
        ("jpg", false),
    ] {
        assert_eq!(is_rotatable(Path::new(name)), offered, "{name}");
    }
}
