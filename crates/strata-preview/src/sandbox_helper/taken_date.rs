// SPDX-License-Identifier: MIT

//! Reads the date a picture or video was taken, without decoding any of it.

use std::{
    fs::File,
    io::{BufReader, Read, Seek},
    path::Path,
};

use exif::{Exif, In, Tag, Value};

use super::isobmff;
use crate::sandbox::taken_date::{TakenDate, WallTime};

/// The tags sit near the start of a TIFF or RAW file; its pixels follow.
const TIFF_HEAD_BYTES: u64 = 4 * 1024 * 1024;

pub(super) fn read(input: &Path) -> Result<Vec<u8>, String> {
    let mut file = BufReader::new(File::open(input).map_err(|error| error.to_string())?);
    let clock = read_exif(&mut file).and_then(|exif| clock(&exif));
    let unix_seconds = if clock.is_none() {
        isobmff::recorded(&mut file)
    } else {
        None
    };
    serde_json::to_vec(&TakenDate {
        clock,
        unix_seconds,
    })
    .map_err(|error| error.to_string())
}

fn read_exif(file: &mut BufReader<File>) -> Option<Exif> {
    let mut reader = exif::Reader::new();
    reader.continue_on_error(true);
    let mut magic = [0; 4];
    file.read_exact(&mut magic).ok()?;
    file.rewind().ok()?;
    let exif = match magic {
        // Olympus and Panasonic put their own number where TIFF has 42.
        [b'I', b'I', b'R', _]
        | [b'I', b'I', b'U', 0]
        | [b'I', b'I', 42, 0]
        | [b'M', b'M', 0, 42] => {
            let mut head = Vec::new();
            file.take(TIFF_HEAD_BYTES).read_to_end(&mut head).ok()?;
            if magic[0] == b'I' {
                head[2..4].copy_from_slice(&[42, 0]);
            }
            reader.read_raw(head)
        }
        _ => {
            // Fujifilm wraps a JPEG that has the tags.
            if magic == *b"FUJI" {
                file.seek(std::io::SeekFrom::Start(84)).ok()?;
                let mut offset = [0; 4];
                file.read_exact(&mut offset).ok()?;
                file.seek(std::io::SeekFrom::Start(u32::from_be_bytes(offset).into()))
                    .ok()?;
            }
            reader.read_from_container(file)
        }
    };
    exif.or_else(|error| error.distill_partial_result(|_| {}))
        .ok()
}

/// The moment of the exposure, else of its scan. The plain `DateTime` tag is when an
/// editor last wrote the file.
fn clock(exif: &Exif) -> Option<WallTime> {
    [Tag::DateTimeOriginal, Tag::DateTimeDigitized]
        .into_iter()
        .find_map(|tag| {
            let Value::Ascii(values) = &exif.get_field(tag, In::PRIMARY)?.value else {
                return None;
            };
            let date = exif::DateTime::from_ascii(values.first()?).ok()?;
            let clock = WallTime {
                year: date.year.into(),
                month: date.month,
                day: date.day,
                hour: date.hour,
                minute: date.minute,
                second: date.second,
            };
            clock.is_plausible().then_some(clock)
        })
}

#[cfg(test)]
mod tests;
