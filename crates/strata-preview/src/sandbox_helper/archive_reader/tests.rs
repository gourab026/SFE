// SPDX-License-Identifier: MIT

use super::*;
use crate::archive_stream::Record;
use std::{io::Cursor, path::PathBuf};

const README: &[u8] = b"hello from a tar\n";

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}

fn written(bytes: &[u8]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("fixture directory");
    let path = dir.path().join("archive");
    std::fs::write(&path, bytes).expect("fixture archive");
    (dir, path)
}

/// The stream's records with each file's contents, or the failure that ends its body.
fn records(path: &Path, format: ArchiveFormat) -> Vec<(Record, Result<Vec<u8>, Failure>)> {
    let mut stream = Vec::new();
    // A failed archive is also reported in the stream itself.
    let _ = run(path, format, &mut stream);
    let mut reader = Cursor::new(stream);
    wire::read_magic(&mut reader).expect("stream magic");
    let mut records = Vec::new();
    loop {
        let record = wire::read_record(&mut reader).expect("record");
        let mut body = Ok(Vec::new());
        if let Record::File(_, size, _) = &record {
            let mut contents = Vec::new();
            body = wire::FileBody::new(&mut reader, *size)
                .read_to_end(&mut contents)
                .map(|_| contents)
                .map_err(Failure::from_io);
        }
        let last = body.is_err() || matches!(record, Record::End | Record::Error(_));
        records.push((record, body));
        if last {
            return records;
        }
    }
}

#[test]
fn an_older_rar_streams_its_file_with_the_archivers_wall_clock() {
    let records = records(&fixture("rar/version.rar"), ArchiveFormat::Rar);
    let metadata = wire::WireMetadata {
        mode: Some(0o100_644),
        // 2015-08-07 17:21:08, without a zone.
        modified: Some(wire::WireTime::Local(1_438_968_068)),
    };
    assert_eq!(
        records,
        [
            (
                Record::File(b"VERSION".to_vec(), Some(11), metadata),
                Ok(b"unrar-0.4.0".to_vec())
            ),
            (Record::End, Ok(Vec::new())),
        ]
    );
}

#[test]
fn a_rar5_keeps_its_unicode_name_and_utc_time() {
    let records = records(&fixture("rar/unicode.rar"), ArchiveFormat::Rar);
    let [
        (Record::File(name, Some(17), metadata), Ok(_)),
        (Record::End, _),
    ] = &records[..]
    else {
        panic!("unexpected records: {records:?}");
    };
    assert_eq!(name, "te…―st✌".as_bytes());
    assert_eq!(
        metadata.modified,
        Some(wire::WireTime::Unix(1_575_909_292)),
        "2019-12-09 16:34:52 UTC"
    );
}

#[test]
fn a_rar_with_a_password_says_so() {
    let encrypted_member = records(&fixture("rar/encrypted.rar"), ArchiveFormat::Rar);
    assert!(
        matches!(
            &encrypted_member[..],
            [(Record::File(..), Err(failure))] if failure.0 == RAR_ENCRYPTED
        ),
        "{encrypted_member:?}"
    );
    assert_eq!(
        records(&fixture("rar/comment-hpw-password.rar"), ArchiveFormat::Rar),
        [(Record::Error(RAR_ENCRYPTED.into()), Ok(Vec::new()))]
    );
}

#[test]
fn a_part_of_a_split_rar_is_refused_before_anything_is_written() {
    // The signatures and main headers of a RAR 4 and a RAR 5 first part.
    let rar4: &[u8] = b"Rar!\x1a\x07\x00\x5a\x6e\x73\x11\x01\x0d\x00\x00\x00\x00\x00\x00\x00";
    let rar5: &[u8] = b"Rar!\x1a\x07\x01\x00\xd1\x46\xb5\x18\x0a\x01\x05\x06\x01\x05\x01";
    for part in [rar4, rar5] {
        let (_dir, path) = written(part);
        assert_eq!(
            records(&path, ArchiveFormat::Rar),
            [(Record::Error(RAR_SPLIT.into()), Ok(Vec::new()))]
        );
    }
}

#[test]
fn a_compressed_tar_streams_as_one_file_of_unknown_size() {
    for (name, format) in [
        ("tar/sample.tar.xz", ArchiveFormat::TarXz),
        ("tar/sample.tar.bz2", ArchiveFormat::TarBz2),
        ("tar/sample.tar.zst", ArchiveFormat::TarZst),
    ] {
        let records = records(&fixture(name), format);
        let [(Record::File(_, None, _), Ok(tar)), (Record::End, _)] = &records[..] else {
            panic!("{name}: unexpected records");
        };
        let contains = |needle: &[u8]| tar.windows(needle.len()).any(|window| window == needle);
        assert!(contains(README), "{name}");
        assert!(contains(b"docs/latest"), "{name}");
    }
}

#[test]
fn damage_and_truncation_never_pass_as_a_complete_file() {
    for (name, format) in [
        ("tar/sample.tar.xz", ArchiveFormat::TarXz),
        ("tar/sample.tar.bz2", ArchiveFormat::TarBz2),
        ("tar/sample.tar.zst", ArchiveFormat::TarZst),
        ("rar/version.rar", ArchiveFormat::Rar),
    ] {
        let original = std::fs::read(fixture(name)).expect("fixture");
        let middle = original.len() / 2;
        let mut damaged = original.clone();
        damaged[middle] ^= 0xff;
        for bytes in [&damaged[..], &original[..middle], b"plain text", b""] {
            let (_dir, path) = written(bytes);
            let complete = records(&path, format)
                .last()
                .is_some_and(|(record, body)| *record == Record::End && body.is_ok());
            assert!(!complete, "{name}, {} bytes", bytes.len());
        }
    }
}

#[test]
fn a_comic_without_images_has_no_cover() {
    assert_eq!(
        cover_image(&fixture("rar/version.rar")).expect_err("no image"),
        "Comic archive has no bounded image"
    );
}

fn disc_image(name: &str) -> (tempfile::TempDir, PathBuf) {
    let image = std::fs::File::open(fixture(name)).expect("fixture");
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(image)
        .read_to_end(&mut bytes)
        .expect("disc image");
    written(&bytes)
}

fn names_and_modes(records: &[(Record, Result<Vec<u8>, Failure>)]) -> Vec<(String, Option<u32>)> {
    records
        .iter()
        .filter_map(|(record, body)| {
            assert!(body.is_ok(), "{record:?}: {body:?}");
            match record {
                Record::Directory(name, metadata) | Record::File(name, _, metadata) => Some((
                    String::from_utf8(name.clone()).expect("UTF-8 name"),
                    metadata.mode.map(|mode| mode & 0o777),
                )),
                Record::End => None,
                other => panic!("unexpected record: {other:?}"),
            }
        })
        .collect()
}

#[test]
fn a_disc_image_streams_full_names_that_the_user_can_change_and_delete() {
    for (name, folder_mode, file_mode) in [
        ("archives/joliet.iso.gz", 0o755, 0o644),
        ("archives/bridge.iso.gz", 0o775, 0o664),
    ] {
        let (_dir, path) = disc_image(name);
        let entries = names_and_modes(&records(&path, ArchiveFormat::Iso));
        let mode = |wanted: &str| {
            entries
                .iter()
                .find(|(entry, _)| entry == wanted)
                .and_then(|(_, mode)| *mode)
        };
        assert_eq!(mode("Sub"), Some(folder_mode), "{name}: {entries:?}");
        assert_eq!(mode("readme.txt"), Some(0o644), "{name}: {entries:?}");
        assert_eq!(
            mode("Sub/A long name with ünï.txt"),
            Some(file_mode),
            "{name}: {entries:?}"
        );
    }
}

#[test]
fn a_disc_image_that_only_holds_a_note_about_udf_is_refused() {
    let (_dir, path) = disc_image("archives/note.iso.gz");
    assert_eq!(
        records(&path, ArchiveFormat::Iso),
        [(Record::Error(UDF_IMAGE.into()), Ok(Vec::new()))]
    );
}

#[test]
fn a_cabinet_keeps_its_folders_and_the_archivers_wall_clock() {
    let records = records(&fixture("archives/sample.cab"), ArchiveFormat::Cab);
    let [
        (Record::File(hello, _, metadata), Ok(contents)),
        (Record::File(more, ..), Ok(_)),
        (Record::End, _),
    ] = &records[..]
    else {
        panic!("unexpected records: {records:?}");
    };
    assert_eq!(hello, b"hello.txt");
    assert_eq!(contents, b"hello from a cab\n");
    assert_eq!(more, b"sub/more.txt");
    assert_eq!(
        metadata.modified,
        Some(wire::WireTime::Local(1_709_618_828))
    );
}

#[test]
fn a_debian_package_streams_its_three_parts() {
    let records = records(&fixture("archives/sample.deb"), ArchiveFormat::Ar);
    let names: Vec<_> = names_and_modes(&records)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(names, ["debian-binary", "control.tar.xz", "data.tar.xz"]);
}
