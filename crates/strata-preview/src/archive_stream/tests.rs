// SPDX-License-Identifier: MIT

use super::*;
use std::io::Cursor;

const METADATA: WireMetadata = WireMetadata {
    mode: Some(0o100_644),
    modified: Some(WireTime::Unix(1_438_526_468)),
};

fn raw_record(kind: u32, text: &[u8], size: u64, mode: u32, time: (u32, u64)) -> Vec<u8> {
    let mut buffer = Vec::new();
    buffer.extend_from_slice(&kind.to_le_bytes());
    buffer.extend_from_slice(&(text.len() as u32).to_le_bytes());
    buffer.extend_from_slice(&size.to_le_bytes());
    buffer.extend_from_slice(&mode.to_le_bytes());
    buffer.extend_from_slice(&time.0.to_le_bytes());
    buffer.extend_from_slice(&time.1.to_le_bytes());
    buffer.extend_from_slice(text);
    buffer
}

#[test]
fn directory_and_end_records_round_trip() {
    let mut buffer = Vec::new();
    write_directory(&mut buffer, b"photos", METADATA).expect("wire protocol round trip");
    write_directory(&mut buffer, b"plain", WireMetadata::default())
        .expect("wire protocol round trip");
    let local = WireMetadata {
        mode: None,
        modified: Some(WireTime::Local(-1)),
    };
    write_directory(&mut buffer, b"local", local).expect("wire protocol round trip");
    write_end(&mut buffer).expect("wire protocol round trip");
    let mut reader = Cursor::new(buffer);
    assert_eq!(
        read_record(&mut reader).expect("wire protocol round trip"),
        Record::Directory(b"photos".to_vec(), METADATA)
    );
    assert_eq!(
        read_record(&mut reader).expect("wire protocol round trip"),
        Record::Directory(b"plain".to_vec(), WireMetadata::default())
    );
    assert_eq!(
        read_record(&mut reader).expect("wire protocol round trip"),
        Record::Directory(b"local".to_vec(), local)
    );
    assert_eq!(
        read_record(&mut reader).expect("wire protocol round trip"),
        Record::End
    );
}

#[test]
fn file_record_and_ok_trailer_round_trip() {
    let mut buffer = Vec::new();
    write_file_header(&mut buffer, b"report.txt", Some(4), METADATA)
        .expect("wire protocol round trip");
    write_chunk(&mut buffer, b"data").expect("wire protocol round trip");
    write_file_ok(&mut buffer).expect("wire protocol round trip");
    let mut reader = Cursor::new(buffer);
    assert_eq!(
        read_record(&mut reader).expect("wire protocol round trip"),
        Record::File(b"report.txt".to_vec(), Some(4), METADATA)
    );
    let mut body = FileBody::new(&mut reader, Some(4));
    let mut content = Vec::new();
    body.read_to_end(&mut content)
        .expect("wire protocol round trip");
    assert_eq!(content, b"data");
}

#[test]
fn a_file_of_undeclared_size_reads_to_its_trailer() {
    let mut buffer = Vec::new();
    write_file_header(&mut buffer, b"data", None, METADATA).expect("fixture stream");
    write_chunk(&mut buffer, b"first ").expect("fixture stream");
    write_chunk(&mut buffer, b"second").expect("fixture stream");
    write_file_ok(&mut buffer).expect("fixture stream");
    let mut reader = Cursor::new(buffer);
    assert_eq!(
        read_record(&mut reader).expect("file record"),
        Record::File(b"data".to_vec(), None, METADATA)
    );
    let mut content = Vec::new();
    FileBody::new(&mut reader, None)
        .read_to_end(&mut content)
        .expect("member contents");
    assert_eq!(content, b"first second");
}

#[test]
fn links_keep_their_kind_and_the_bytes_of_both_names() {
    for kind in [LinkKind::Symbolic, LinkKind::Hard] {
        let link = Link {
            kind,
            name: vec![b'a', 0xff],
            target: vec![b'b', 0xfe],
        };
        let mut buffer = Vec::new();
        write_link(&mut buffer, &link, METADATA).expect("fixture stream");
        write_end(&mut buffer).expect("fixture stream");
        let mut reader = Cursor::new(buffer);
        assert_eq!(
            read_record(&mut reader).expect("link record"),
            Record::Link(link, METADATA)
        );
        assert_eq!(read_record(&mut reader).expect("end record"), Record::End);
    }
}

#[test]
fn failed_member_with_no_body_reports_error_before_any_file_bytes() {
    let failure = Failure::from("member failed");
    let mut buffer = Vec::new();
    write_file_failed(&mut buffer, &failure).expect("fixture stream");
    let mut reader = Cursor::new(buffer);
    let mut contents = Vec::new();
    let error = FileBody::new(&mut reader, Some(18))
        .read_to_end(&mut contents)
        .expect_err("member must fail");
    assert_eq!(Failure::from_io(error), failure);
    assert!(contents.is_empty());
}

#[test]
fn unknown_trailer_statuses_are_rejected() {
    for (status, message) in [(0u32, b"x".as_slice()), (2, b"".as_slice())] {
        let mut buffer = Vec::new();
        buffer.extend_from_slice(&status.to_le_bytes());
        buffer.extend_from_slice(&(message.len() as u32).to_le_bytes());
        buffer.extend_from_slice(message);
        assert!(
            read_file_trailer(&mut Cursor::new(buffer)).is_err(),
            "{status}"
        );
    }
}

#[test]
fn truncated_member_cannot_report_success() {
    let mut buffer = Vec::new();
    write_chunk(&mut buffer, b"abc").expect("fixture stream");
    write_file_ok(&mut buffer).expect("fixture stream");
    let mut reader = Cursor::new(buffer);
    let mut body = FileBody::new(&mut reader, Some(5));
    let mut contents = Vec::new();
    assert!(body.read_to_end(&mut contents).is_err());
    assert_eq!(contents, b"abc");
}

#[test]
fn a_stream_that_ends_too_soon_says_the_helper_stopped() {
    let mut chunk = 5_u32.to_le_bytes().to_vec();
    chunk.extend(b"abc");
    let mut contents = Vec::new();
    for error in [
        read_magic(&mut Cursor::new(&MAGIC[..3])).expect_err("a cut magic"),
        read_record(&mut Cursor::new([0; 4])).expect_err("a cut record"),
        FileBody::new(&mut Cursor::new(chunk), Some(5))
            .read_to_end(&mut contents)
            .expect_err("a cut member"),
    ] {
        assert_eq!(Failure::from_io(error), Failure::from(HELPER_STOPPED));
    }
}

#[test]
fn error_record_round_trips_the_message() {
    let failure = Failure::from("Unable to open the archive");
    let mut buffer = Vec::new();
    write_error(&mut buffer, &failure).expect("wire protocol round trip");
    assert_eq!(
        read_record(&mut Cursor::new(buffer)).expect("wire protocol round trip"),
        Record::Error(failure)
    );
}

#[test]
fn magic_rejects_a_mismatched_stream() {
    for stale in [b"NOTSFEXX", b"STRRAR03", b"SFEARC00"] {
        assert!(read_magic(&mut Cursor::new(stale.to_vec())).is_err());
    }
    let mut buffer = Vec::new();
    write_magic(&mut buffer).expect("wire protocol round trip");
    assert!(read_magic(&mut Cursor::new(buffer)).is_ok());
}

#[test]
fn oversized_text_length_is_rejected_before_allocating() {
    let mut buffer = raw_record(0, b"", 0, NO_MODE, (0, 0));
    buffer[4..8].copy_from_slice(&(16 * 1024 * 1024u32).to_le_bytes());
    let mut reader = Cursor::new(buffer);
    assert!(read_record(&mut reader).is_err());
}

#[test]
fn records_reject_malformed_names_sizes_metadata_or_times() {
    assert!(read_record(&mut Cursor::new(raw_record(2, b"", 0, NO_MODE, (0, 0)))).is_ok());
    for record in [
        raw_record(2, b"x", 0, NO_MODE, (0, 0)),
        raw_record(2, b"", 1, NO_MODE, (0, 0)),
        raw_record(2, b"", 0, 0o644, (0, 0)),
        raw_record(3, b"failed", 0, NO_MODE, (1, 1)),
        raw_record(3, b"failed", 1, NO_MODE, (0, 0)),
        raw_record(0, b"dir", 1, NO_MODE, (0, 0)),
        raw_record(0, b"dir", 0, NO_MODE, (0, 1)),
        raw_record(0, b"dir", 0, NO_MODE, (3, 0)),
        raw_record(4, b"link", u64::MAX, NO_MODE, (0, 0)),
    ] {
        assert!(read_record(&mut Cursor::new(record)).is_err());
    }
}

#[test]
fn unknown_record_kind_is_rejected() {
    for kind in [6, 9] {
        let buffer = raw_record(kind, b"", 0, NO_MODE, (0, 0));
        assert!(read_record(&mut Cursor::new(buffer)).is_err(), "{kind}");
    }
}

#[test]
fn only_messages_must_be_utf8() {
    let name = raw_record(0, &[0xff], 0, NO_MODE, (0, 0));
    assert_eq!(
        read_record(&mut Cursor::new(name)).expect("a name keeps its bytes"),
        Record::Directory(vec![0xff], WireMetadata::default())
    );
    let message = raw_record(3, &[0xff], 0, NO_MODE, (0, 0));
    assert!(read_record(&mut Cursor::new(message)).is_err());
}
