// SPDX-License-Identifier: MIT

use std::io::Cursor;

use super::*;

struct Program {
    machine: u16,
    mark: &'static [u8],
    segments: &'static [u32],
    tail: &'static [u8],
}

fn parsed(program: &Program) -> Option<Header> {
    let mut bytes = vec![0u8; 64];
    bytes[..4].copy_from_slice(b"\x7fELF");
    bytes[4] = 2;
    bytes[5] = 1;
    bytes[8..8 + program.mark.len()].copy_from_slice(program.mark);
    bytes[18..20].copy_from_slice(&program.machine.to_le_bytes());
    bytes[0x20] = 64;
    bytes[0x36] = 56;
    bytes[0x38] = program.segments.len() as u8;
    for kind in program.segments {
        let mut segment = [0u8; 56];
        segment[..4].copy_from_slice(&kind.to_le_bytes());
        bytes.extend_from_slice(&segment);
    }
    bytes.extend_from_slice(program.tail);
    Header::parse(&mut Cursor::new(bytes))
}

#[test]
fn a_program_is_told_from_an_appimage_by_its_mark() {
    for (mark, marked) in [
        (&b"AI\x01"[..], true),
        (b"AI\x02", true),
        (b"AI\x03", false),
        (b"", false),
    ] {
        let header = parsed(&Program {
            machine: MACHINE_X86_64,
            mark,
            segments: &[],
            tail: b"",
        });
        assert_eq!(header.map(|header| header.marked), Some(marked), "{mark:?}");
    }
    let script = b"#!/bin/sh\n".repeat(10);
    assert_eq!(Header::parse(&mut Cursor::new(script)), None);
}

#[test]
fn the_program_tells_what_it_needs_from_the_system() {
    for (segments, tail, dynamic, unpacks) in [
        (&[1u32, 3, 2][..], &b""[..], true, false),
        (&[1, 2], b"..APPIMAGE_EXTRACT_AND_RUN..", false, true),
    ] {
        let header = parsed(&Program {
            machine: MACHINE_X86_64,
            mark: b"AI\x02",
            segments,
            tail,
        })
        .expect("an AppImage");
        assert_eq!((header.dynamic, header.unpacks), (dynamic, unpacks));
    }
}

#[test]
fn an_appimage_mounts_itself_only_with_everything_it_needs() {
    const FULL: System = System {
        fuse: true,
        fusermount: true,
        fusermount3: true,
        libfuse2: true,
    };
    let no_libfuse2 = System {
        libfuse2: false,
        ..FULL
    };
    let no_commands = System {
        fusermount: false,
        fusermount3: false,
        ..FULL
    };
    let no_device = System {
        fuse: false,
        ..FULL
    };
    for (system, older, newer) in [
        (FULL, true, true),
        (no_libfuse2, false, true),
        (no_commands, false, false),
        (no_device, false, false),
    ] {
        for (segments, mounts) in [(&[1u32, 3][..], older), (&[1], newer)] {
            let header = parsed(&Program {
                machine: MACHINE_X86_64,
                mark: b"AI\x02",
                segments,
                tail: b"",
            })
            .expect("an AppImage");
            assert_eq!(header.mounts_itself(&system), mounts, "{system:?}");
        }
    }
}

#[test]
fn only_processors_this_computer_cannot_stand_in_for_are_foreign() {
    for (machine, host, foreign) in [
        (MACHINE_X86_64, "x86_64", None),
        (MACHINE_386, "x86_64", None),
        (MACHINE_AARCH64, "x86_64", Some("aarch64")),
        (MACHINE_X86_64, "aarch64", Some("x86_64")),
        (MACHINE_X86_64, "x86", Some("x86_64")),
        (0xffff, "x86_64", None),
    ] {
        let header = parsed(&Program {
            machine,
            mark: b"AI\x02",
            segments: &[],
            tail: b"",
        })
        .expect("an AppImage");
        assert_eq!(header.foreign_processor(host), foreign, "{machine} {host}");
    }
}
