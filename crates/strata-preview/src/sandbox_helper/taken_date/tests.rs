// SPDX-License-Identifier: MIT

use super::*;

fn tiff(fields: &[(Tag, &str)]) -> Vec<u8> {
    let fields: Vec<_> = fields
        .iter()
        .map(|(tag, value)| exif::Field {
            tag: *tag,
            ifd_num: In::PRIMARY,
            value: Value::Ascii(vec![value.as_bytes().to_vec()]),
        })
        .collect();
    let mut writer = exif::experimental::Writer::new();
    for field in &fields {
        writer.push_field(field);
    }
    let mut output = std::io::Cursor::new(Vec::new());
    writer.write(&mut output, true).expect("EXIF fixture");
    output.into_inner()
}

fn jpeg(tiff: &[u8]) -> Vec<u8> {
    let mut bytes = vec![0xff, 0xd8, 0xff, 0xe1];
    let length = u16::try_from(tiff.len() + 8).expect("one segment");
    bytes.extend(length.to_be_bytes());
    bytes.extend(b"Exif\0\0");
    bytes.extend(tiff);
    bytes.extend([0xff, 0xd9]);
    bytes
}

fn movie(version: u8, created: u64) -> Vec<u8> {
    let mut header = vec![version, 0, 0, 0];
    if version == 1 {
        header.extend(created.to_be_bytes());
    } else {
        header.extend(u32::try_from(created).expect("a 32-bit time").to_be_bytes());
    }
    header.extend([0; 16]);
    let mvhd = boxed(b"mvhd", &header);
    [
        boxed(b"ftyp", b"qt  \0\0\0\0"),
        boxed(b"mdat", &[7; 500]),
        boxed(b"moov", &mvhd),
    ]
    .concat()
}

fn boxed(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let size = u32::try_from(payload.len() + 8).expect("a small box");
    [&size.to_be_bytes()[..], kind, payload].concat()
}

fn taken(bytes: &[u8]) -> TakenDate {
    let folder = tempfile::tempdir().expect("fixture folder");
    let path = folder.path().join("picture");
    std::fs::write(&path, bytes).expect("fixture");
    TakenDate::from_json(&read(&path).expect("readable")).expect("valid answer")
}

fn month(bytes: &[u8]) -> Option<(i32, u8)> {
    taken(bytes).clock.map(|clock| (clock.year, clock.month))
}

#[test]
fn the_exposure_counts_and_an_edit_does_not() {
    let exposed = tiff(&[
        (Tag::DateTime, "2026:01:02 03:04:05"),
        (Tag::DateTimeOriginal, "2019:07:20 21:17:40"),
    ]);
    assert_eq!(month(&jpeg(&exposed)), Some((2019, 7)));
    assert_eq!(month(&exposed), Some((2019, 7)));
    let mut olympus = exposed.clone();
    olympus[2..4].copy_from_slice(b"RO");
    assert_eq!(month(&olympus), Some((2019, 7)));

    let scanned = tiff(&[
        (Tag::DateTimeOriginal, "0000:00:00 00:00:00"),
        (Tag::DateTimeDigitized, "2008:12:31 00:00:00"),
    ]);
    assert_eq!(month(&jpeg(&scanned)), Some((2008, 12)));

    let edited = tiff(&[(Tag::DateTime, "2026:01:02 03:04:05")]);
    assert_eq!(taken(&jpeg(&edited)), TakenDate::default());
}

#[test]
fn a_movie_says_when_it_was_recorded() {
    let recorded = 2_082_844_800 + 1_563_657_460;
    for version in [0, 1] {
        assert_eq!(
            taken(&movie(version, recorded)).unix_seconds,
            Some(1_563_657_460)
        );
        assert_eq!(taken(&movie(version, 0)), TakenDate::default());
    }
}

#[test]
fn damaged_files_have_no_date() {
    let picture = jpeg(&tiff(&[(Tag::DateTimeOriginal, "2019:07:20 21:17:40")]));
    assert_eq!(taken(&picture[..24]), TakenDate::default());
    assert_eq!(taken(b"not a picture"), TakenDate::default());
    assert_eq!(taken(b"FUJIFILM"), TakenDate::default());
    let mut endless = movie(0, 1);
    endless.truncate(30);
    assert_eq!(taken(&endless), TakenDate::default());
}
