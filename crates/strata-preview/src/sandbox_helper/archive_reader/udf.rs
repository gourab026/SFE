// SPDX-License-Identifier: MIT

//! Recognises UDF, the file system of Windows and video discs. libarchive reads only
//! the ISO 9660 side of an image, which may hold nothing but a note about UDF.

use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

const SECTOR_BYTES: u64 = 2048;
const FIRST_DESCRIPTOR: u64 = 16;
const MAX_DESCRIPTORS: usize = 64;

/// Looks for an "NSR" descriptor in the volume recognition sequence.
pub(super) fn is_udf(path: &Path) -> bool {
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    if file
        .seek(SeekFrom::Start(FIRST_DESCRIPTOR * SECTOR_BYTES))
        .is_err()
    {
        return false;
    }
    let mut sector = [0; SECTOR_BYTES as usize];
    for _ in 0..MAX_DESCRIPTORS {
        if file.read_exact(&mut sector).is_err() {
            return false;
        }
        match &sector[1..6] {
            b"NSR02" | b"NSR03" => return true,
            b"CD001" | b"BEA01" | b"BOOT2" | b"CDW02" => {}
            _ => return false,
        }
    }
    false
}
