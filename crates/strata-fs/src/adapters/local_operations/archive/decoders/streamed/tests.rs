// SPDX-License-Identifier: MIT

use super::*;
use crate::{sandbox_helper::archive_reader::Decompressed, services::TransferReport};
use std::{
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::PathBuf,
    sync::atomic::AtomicUsize,
    time::{Duration, UNIX_EPOCH},
};

const INVALID: &str = "This file is not a valid archive or is damaged.";

fn at(seconds: u64) -> Option<SystemTime> {
    Some(UNIX_EPOCH + Duration::from_secs(seconds))
}

/// Decodes in this process, where production reads the sandboxed helper's pipe.
fn extract_decompressed(archive: &Path, format: ArchiveFormat, destination: &Path) -> Extracted {
    let (progress, cancelled) = (AtomicUsize::new(0), AtomicBool::new(false));
    let mut report = TransferReport::default();
    let session =
        ExtractionSession::open(destination, "sample", &progress, &cancelled, &mut report)?;
    let mut decoder = Decompressed::open(archive, format).map_err(archive_failed)?;
    let mut body = MemberBody {
        reader: &mut decoder,
        cancelled: &cancelled,
    };
    extract_tar_input(TarInput::Decompressed(&mut body), session, &cancelled)
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/tar")
        .join(name)
}

#[test]
fn a_compressed_tar_keeps_links_modes_and_times() {
    for (name, format) in [
        ("sample.tar.xz", ArchiveFormat::TarXz),
        ("sample.tar.bz2", ArchiveFormat::TarBz2),
        ("sample.tar.zst", ArchiveFormat::TarZst),
    ] {
        let root = tempfile::tempdir().expect("destination");
        let outcome = extract_decompressed(&fixture(name), format, root.path());
        assert!(
            matches!(outcome, Ok(ArchiveOutcome::Completed(_))),
            "{name}: {outcome:?}"
        );
        let docs = root.path().join("docs");
        let readme = docs.join("readme.txt");
        let metadata = std::fs::metadata(&readme).expect("extracted file");
        assert_eq!(
            std::fs::read(&readme).expect("contents"),
            b"hello from a tar\n"
        );
        assert_eq!(metadata.permissions().mode() & 0o777, 0o640, "{name}");
        assert_eq!(metadata.modified().ok(), at(1_709_618_828), "{name}");
        assert_eq!(
            std::fs::read_link(docs.join("latest")).expect("symbolic link"),
            Path::new("readme.txt")
        );
        let same = std::fs::metadata(docs.join("same.txt")).expect("hard link");
        assert_eq!(same.ino(), metadata.ino(), "{name}");
    }
}

#[test]
fn a_damaged_compressed_tar_is_reported() {
    let root = tempfile::tempdir().expect("destination");
    for name in ["sample.tar.xz", "sample.tar.bz2", "sample.tar.zst"] {
        let format = ArchiveFormat::from_extension(name).expect("format");
        let original = std::fs::read(fixture(name)).expect("fixture");
        let archive = root.path().join(name);
        std::fs::write(&archive, &original[..original.len() / 2]).expect("cut archive");
        let destination = root.path().join(format!("{name}-out"));
        std::fs::create_dir(&destination).expect("destination");
        let error = extract_decompressed(&archive, format, &destination)
            .expect_err("a cut archive must fail");
        assert!(
            matches!(&error, ArchiveError::Failed(message) if message.starts_with(INVALID)),
            "{name}: {error:?}"
        );
    }
}

#[test]
fn stream_error_prefers_cancellation_then_the_members_own_error() {
    let failure = || Failure::from(INVALID);
    let member = || ArchiveError::Failed("The disk is full".to_owned());
    for (cancelled, member_error, expected) in [
        (true, Some(member()), ArchiveError::Cancelled),
        (true, None, ArchiveError::Cancelled),
        (false, Some(member()), member()),
        (false, None, ArchiveError::Failed(INVALID.to_owned())),
    ] {
        assert_eq!(
            stream_error(failure(), member_error, &AtomicBool::new(cancelled)),
            expected
        );
    }
}

#[test]
fn a_failed_member_body_keeps_the_helpers_reason_until_cancelled() {
    let reason = Failure::from("Opening this archive needs too much memory.");
    for (cancelled, expected) in [
        (false, ArchiveError::Failed(reason.0.clone())),
        (true, ArchiveError::Cancelled),
    ] {
        let mut stream = Vec::new();
        crate::archive_stream::write_file_failed(&mut stream, &reason).expect("fixture stream");
        let mut reader = std::io::Cursor::new(stream);
        let mut body = crate::archive_stream::FileBody::new(&mut reader, Some(4));
        let error = MemberBody {
            reader: &mut body,
            cancelled: &AtomicBool::new(cancelled),
        }
        .read(&mut [0; 4])
        .expect_err("a failed trailer must fail the read");
        assert_eq!(super::super::archive_read_failed(error), expected);
    }
}

#[test]
fn wire_metadata_maps_to_member_metadata() {
    // 2015-08-07 17:21:08.
    let clock = 1_438_968_068;
    let local = glib::DateTime::from_local(2015, 8, 7, 17, 21, 8.0)
        .expect("valid local time")
        .to_unix();
    for (modified, expected) in [
        (None, None),
        (Some(WireTime::Unix(clock)), at(1_438_968_068)),
        (
            Some(WireTime::Local(clock)),
            at(local.try_into().expect("after 1970")),
        ),
        (Some(WireTime::Unix(-1)), None),
        (Some(WireTime::Local(i64::MIN)), None),
    ] {
        let wire = WireMetadata {
            mode: None,
            modified,
        };
        assert_eq!(member_metadata(wire, false).modified, expected);
    }
    for (mode, directory, applied) in [
        (0o040_755, true, true),
        (0o040_755, false, false),
        (0o100_644, true, false),
        (0o120_777, false, false),
    ] {
        let wire = WireMetadata {
            mode: Some(mode),
            modified: None,
        };
        assert_eq!(
            member_metadata(wire, directory).mode,
            applied.then_some(mode),
            "{mode:o}"
        );
    }
}

#[test]
fn a_gzipped_file_is_extracted_under_its_own_name_and_checked() {
    use std::io::Write;
    let root = tempfile::tempdir().expect("fixture");
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(b"one line\n").expect("compress");
    let intact = encoder.finish().expect("compress");
    let mut wrong_checksum = intact.clone();
    let checksum = wrong_checksum.len() - 6;
    wrong_checksum[checksum] ^= 1;
    for (bytes, complete) in [(&intact, true), (&wrong_checksum, false)] {
        let archive = root.path().join("notes.txt.gz");
        std::fs::write(&archive, bytes).expect("archive");
        let destination = tempfile::tempdir().expect("destination");
        let (progress, cancelled) = (AtomicUsize::new(0), AtomicBool::new(false));
        let mut report = TransferReport::default();
        let session = ExtractionSession::open(
            destination.path(),
            "notes.txt.gz",
            &progress,
            &cancelled,
            &mut report,
        )
        .expect("session");
        let outcome = super::super::extract_gzip(&archive, "notes.txt", session, &cancelled);
        assert_eq!(
            matches!(outcome, Ok(ArchiveOutcome::Completed(_))),
            complete,
            "{outcome:?}"
        );
        if complete {
            assert_eq!(
                std::fs::read(destination.path().join("notes.txt")).expect("contents"),
                b"one line\n"
            );
        }
    }
}
