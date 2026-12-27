// SPDX-License-Identifier: MIT

use super::*;

fn png(picture: &DynamicImage, extra: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
    let mut bytes = Vec::new();
    PngEncoder::new(&mut bytes)
        .write_image(
            picture.as_bytes(),
            picture.width(),
            picture.height(),
            picture.color().into(),
        )
        .expect("encoded");
    let mut parts = chunks(&bytes);
    let mut with_extra = bytes[..SIGNATURE].to_vec();
    with_extra.extend(parts.next().expect("header").whole);
    for (kind, data) in extra {
        with_extra.extend(chunk(*kind, data).expect("chunk"));
    }
    for part in parts {
        with_extra.extend(part.whole);
    }
    with_extra
}

fn rotate(bytes: &[u8], turn: Turn) -> Result<Vec<u8>, String> {
    let folder = tempfile::tempdir().expect("folder");
    let path = folder.path().join("picture.png");
    fs::write(&path, bytes).expect("picture");
    run(&path, turn)
}

fn decoded(bytes: &[u8]) -> DynamicImage {
    image::load_from_memory_with_format(bytes, image::ImageFormat::Png).expect("a valid PNG")
}

fn data_of(bytes: &[u8], kind: &[u8; 4]) -> Option<Vec<u8>> {
    chunks(bytes)
        .find(|chunk| chunk.kind == kind)
        .map(|chunk| chunk.data.to_vec())
}

fn deep_picture() -> DynamicImage {
    let pixels: Vec<u16> = (0..3 * 2 * 4).map(|value| value * 2_731 + 7).collect();
    DynamicImage::ImageRgba16(image::ImageBuffer::from_raw(3, 2, pixels).expect("pixels"))
}

#[test]
fn turning_keeps_every_bit_of_every_pixel() {
    let picture = deep_picture();
    let bytes = png(&picture, &[]);
    let right = rotate(&bytes, Turn::Right).expect("rotated");
    assert_eq!(decoded(&right), picture.rotate90());
    assert_eq!(decoded(&rotate(&right, Turn::Left).expect("back")), picture);
}

#[test]
fn what_the_picture_says_about_itself_is_kept() {
    let resolution = [&3_000_u32.to_be_bytes()[..], &2_000_u32.to_be_bytes(), &[1]].concat();
    let bytes = png(
        &deep_picture(),
        &[
            (b"gAMA", &45_455_u32.to_be_bytes()),
            (b"pHYs", &resolution),
            (b"tEXt", b"Author\0Somebody"),
            (b"sBIT", &[8, 8, 8, 8]),
        ],
    );
    let rotated = rotate(&bytes, Turn::Left).expect("rotated");
    decoded(&rotated);
    assert_eq!(data_of(&rotated, b"gAMA"), data_of(&bytes, b"gAMA"));
    assert_eq!(data_of(&rotated, b"tEXt"), data_of(&bytes, b"tEXt"));
    let swapped = [&2_000_u32.to_be_bytes()[..], &3_000_u32.to_be_bytes(), &[1]].concat();
    assert_eq!(data_of(&rotated, b"pHYs"), Some(swapped));
    assert_eq!(data_of(&rotated, b"sBIT"), None);
}

/// A PNG whose EXIF already turns it must not end up turned twice.
#[test]
fn an_orientation_in_the_exif_moves_into_the_pixels() {
    let mut exif = b"MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0".to_vec();
    let picture = deep_picture();
    let rotated = rotate(&png(&picture, &[(b"eXIf", &exif)]), Turn::Right).expect("rotated");
    assert_eq!(decoded(&rotated), picture.rotate180());
    exif[19] = 1;
    assert_eq!(data_of(&rotated, b"eXIf"), Some(exif));
}

#[test]
fn animated_and_damaged_pictures_are_refused() {
    let animated = png(&deep_picture(), &[(b"acTL", &[0, 0, 0, 1, 0, 0, 0, 0])]);
    assert_eq!(
        rotate(&animated, Turn::Left),
        Err("Animated pictures can't be rotated".to_owned())
    );
    let whole = png(&deep_picture(), &[]);
    assert!(rotate(&whole[..whole.len() - 30], Turn::Left).is_err());
}
