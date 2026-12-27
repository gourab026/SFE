// SPDX-License-Identifier: MIT

//! Recognises RAR archives that libarchive cannot read, which it would otherwise
//! report as damaged, or extract in part.

use std::{fs::File, io::Read, path::Path};

const RAR4_SIGNATURE: &[u8] = b"Rar!\x1a\x07\x00";
const RAR5_SIGNATURE: &[u8] = b"Rar!\x1a\x07\x01\x00";

const RAR4_MAIN_HEADER: u8 = 0x73;
const RAR4_VOLUME: u16 = 0x0001;
const RAR4_ENCRYPTED_HEADERS: u16 = 0x0080;

const RAR5_MAIN_HEADER: u64 = 1;
const RAR5_ENCRYPTION_HEADER: u64 = 4;
const RAR5_HAS_EXTRA_AREA: u64 = 0x0001;
const RAR5_VOLUME: u64 = 0x0001;

const HEADER_BYTES: u64 = 64;

pub(super) fn unsupported(path: &Path) -> Option<&'static str> {
    let mut head = Vec::new();
    File::open(path)
        .and_then(|file| file.take(HEADER_BYTES).read_to_end(&mut head))
        .ok()?;
    if let Some(header) = head.strip_prefix(RAR5_SIGNATURE) {
        rar5(header)
    } else {
        rar4(head.strip_prefix(RAR4_SIGNATURE)?)
    }
}

/// CRC (2 bytes), type (1), flags (2).
fn rar4(header: &[u8]) -> Option<&'static str> {
    let [_, _, RAR4_MAIN_HEADER, low, high, ..] = header else {
        return None;
    };
    let flags = u16::from_le_bytes([*low, *high]);
    if flags & RAR4_ENCRYPTED_HEADERS != 0 {
        Some(super::RAR_ENCRYPTED)
    } else {
        (flags & RAR4_VOLUME != 0).then_some(super::RAR_SPLIT)
    }
}

/// CRC (4 bytes), then variable-length size, type, flags, extra size and archive flags.
fn rar5(header: &[u8]) -> Option<&'static str> {
    let mut rest = header.get(4..)?;
    let _size = variable_length(&mut rest)?;
    match variable_length(&mut rest)? {
        RAR5_ENCRYPTION_HEADER => Some(super::RAR_ENCRYPTED),
        RAR5_MAIN_HEADER => {
            if variable_length(&mut rest)? & RAR5_HAS_EXTRA_AREA != 0 {
                variable_length(&mut rest)?;
            }
            (variable_length(&mut rest)? & RAR5_VOLUME != 0).then_some(super::RAR_SPLIT)
        }
        _ => None,
    }
}

fn variable_length(bytes: &mut &[u8]) -> Option<u64> {
    let mut value = 0;
    for shift in (0..64).step_by(7) {
        let (byte, rest) = bytes.split_first()?;
        *bytes = rest;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}
