// SPDX-License-Identifier: MIT

use super::*;
use std::io::Cursor;

fn fixture_stream(build: impl FnOnce(&mut Vec<u8>)) -> Cursor<Vec<u8>> {
    let mut bytes = Vec::new();
    wire::write_magic(&mut bytes).expect("fixture stream");
    build(&mut bytes);
    Cursor::new(bytes)
}

#[test]
fn drive_dispatches_directory_and_file_members_in_archive_order() {
    let directory = wire::WireMetadata {
        mode: Some(0o40_755),
        modified: None,
    };
    let file = wire::WireMetadata {
        mode: None,
        modified: Some(wire::WireTime::Unix(1_438_526_468)),
    };
    let reader = fixture_stream(|bytes| {
        wire::write_directory(bytes, b"photos", directory).expect("fixture stream");
        wire::write_file_header(bytes, b"notes.txt", Some(5), file).expect("fixture stream");
        wire::write_chunk(bytes, b"hello").expect("fixture stream");
        wire::write_file_ok(bytes).expect("fixture stream");
        wire::write_end(bytes).expect("fixture stream");
    });

    let mut seen = Vec::new();
    drive(reader, |name, member, metadata| {
        match member {
            Member::Directory => seen.push((name.to_vec(), None, metadata)),
            Member::File { size, body } => {
                let mut content = Vec::new();
                body.read_to_end(&mut content).expect("fixture stream");
                seen.push((name.to_vec(), Some((size, content)), metadata));
            }
            Member::Symlink(_) | Member::HardLink(_) => panic!("the stream holds no link"),
        }
        Ok(())
    })
    .expect("a well-formed stream must succeed");

    assert_eq!(
        seen,
        vec![
            (b"photos".to_vec(), None, directory),
            (
                b"notes.txt".to_vec(),
                Some((Some(5), b"hello".to_vec())),
                file
            ),
        ]
    );
}

#[test]
fn drive_propagates_a_top_level_error_record_and_stops() {
    let failure = wire::Failure::from("Unable to open the archive");
    let reader = fixture_stream(|bytes| {
        wire::write_error(bytes, &failure).expect("fixture stream");
    });
    let mut calls = 0;
    let error = drive(reader, |_, _, _| {
        calls += 1;
        Ok(())
    })
    .expect_err("an error record must fail the stream");
    assert_eq!(error, failure);
    assert_eq!(calls, 0, "no member callback runs after a top-level error");
}

#[test]
fn drive_propagates_a_file_trailer_failure_and_stops_before_end() {
    let failure = wire::Failure::from("CRC mismatch");
    let reader = fixture_stream(|bytes| {
        wire::write_file_header(bytes, b"broken.bin", Some(3), wire::WireMetadata::default())
            .expect("fixture stream");
        wire::write_chunk(bytes, b"abc").expect("fixture stream");
        wire::write_file_failed(bytes, &failure).expect("fixture stream");
        wire::write_end(bytes).expect("fixture stream");
    });
    let mut calls = 0;
    let error = drive(reader, |_, _, _| {
        calls += 1;
        Ok(())
    })
    .expect_err("a failed trailer must fail the stream");
    assert_eq!(error, failure);
    assert_eq!(calls, 1, "the file member callback still runs once");
}

#[test]
fn drive_hands_links_over_with_their_targets() {
    let link = |kind, target: &[u8]| wire::Link {
        kind,
        name: b"link".to_vec(),
        target: target.to_vec(),
    };
    let reader = fixture_stream(|bytes| {
        for link in [
            link(wire::LinkKind::Symbolic, b"../a"),
            link(wire::LinkKind::Hard, b"dir/b"),
        ] {
            wire::write_link(bytes, &link, wire::WireMetadata::default()).expect("fixture stream");
        }
        wire::write_end(bytes).expect("fixture stream");
    });
    let mut seen = Vec::new();
    drive(reader, |_, member, _| {
        seen.push(match member {
            Member::Symlink(target) => ("symbolic", target.to_vec()),
            Member::HardLink(target) => ("hard", target.to_vec()),
            Member::Directory | Member::File { .. } => panic!("the stream holds only links"),
        });
        Ok(())
    })
    .expect("a well-formed stream must succeed");
    assert_eq!(
        seen,
        [("symbolic", b"../a".to_vec()), ("hard", b"dir/b".to_vec())]
    );
}

#[test]
fn drive_stops_immediately_when_on_member_fails() {
    let reader = fixture_stream(|bytes| {
        wire::write_directory(bytes, b"first", wire::WireMetadata::default())
            .expect("fixture stream");
        wire::write_directory(bytes, b"second", wire::WireMetadata::default())
            .expect("fixture stream");
        wire::write_end(bytes).expect("fixture stream");
    });
    let mut calls = 0;
    let error = drive(reader, |name, _, _| {
        calls += 1;
        Err(format!("rejected {}", String::from_utf8_lossy(name)))
    })
    .expect_err("an on_member failure must stop the stream");
    assert_eq!(error, wire::Failure::from("rejected first"));
    assert_eq!(calls, 1, "drive must not continue to the next record");
}

#[test]
fn drive_drains_a_body_the_callback_left_unread_before_the_trailer() {
    let reader = fixture_stream(|bytes| {
        wire::write_file_header(bytes, b"big.bin", Some(5), wire::WireMetadata::default())
            .expect("fixture stream");
        wire::write_chunk(bytes, b"hello").expect("fixture stream");
        wire::write_file_ok(bytes).expect("fixture stream");
        wire::write_end(bytes).expect("fixture stream");
    });
    let mut seen_end = false;
    drive(reader, |_, member, _| {
        if let Member::File { body, .. } = member {
            let mut first_byte = [0u8; 1];
            body.read_exact(&mut first_byte).expect("fixture stream");
            assert_eq!(&first_byte, b"h");
        }
        Ok(())
    })
    .map(|()| seen_end = true)
    .expect("draining the unread body must not desync the stream");
    assert!(seen_end);
}

#[test]
fn extraction_command_binds_the_archive_read_only_with_no_output_directory() {
    let command = extraction_command(
        Path::new("/usr/bin/bwrap"),
        Path::new("/tmp/strata"),
        Path::new("/home/alice/Downloads/untrusted.rar"),
        ArchiveFormat::Rar,
    );
    assert_eq!(command.get_program(), Path::new("/usr/bin/bwrap"));
    let joined = command
        .get_args()
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(joined.contains("--unshare-all"));
    assert!(joined.contains("--ro-bind /home/alice/Downloads/untrusted.rar /input.rar"));
    assert!(joined.contains("--ro-bind /tmp/strata /app/strata"));
    let prlimit = super::runtime::current().prlimit.as_str();
    let arguments: Vec<_> = command.get_args().collect();
    assert!(arguments.windows(2).any(|args| args == ["--", prlimit]));
    assert!(joined.contains("--fsize=0"));
    assert!(joined.contains(&format!("--as={ADDRESS_SPACE_LIMIT_BYTES}")));
    assert!(joined.contains(&format!("--cpu={CPU_TIME_LIMIT_SECS}")));
    assert!(joined.contains("--preview-helper extract-archive rar /input.rar"));
    assert!(!joined.contains("--bind"));
    assert!(!joined.contains("/output"));
    assert!(!joined.contains("--share-net"));
}
