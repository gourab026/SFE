// SPDX-License-Identifier: MIT

//! Finds, or adds, the EXIF orientation in front of a JPEG's picture data.

use std::io::{self, Read, Seek, SeekFrom};

use super::{
    Rotated, Turn,
    exif::{self, Change},
    message,
};

const EXIF: &[u8] = b"Exif\0\0";
const APP0: u8 = 0xe0;
const APP1: u8 = 0xe1;
const DAMAGED: &str = "The picture is damaged or uses unsupported picture data";

struct Segment {
    marker: u8,
    /// Where the data after the length starts.
    data: u64,
    len: u16,
}

impl Segment {
    fn end(&self) -> u64 {
        self.data + u64::from(self.len)
    }
}

/// The next segment, or `None` once the picture data starts.
fn next_segment(file: &mut (impl Read + Seek)) -> io::Result<Option<Segment>> {
    let mut byte = [0];
    file.read_exact(&mut byte)?;
    if byte[0] != 0xff {
        return Err(io::ErrorKind::InvalidData.into());
    }
    while byte[0] == 0xff {
        file.read_exact(&mut byte)?;
    }
    let marker = byte[0];
    if matches!(marker, 0 | 1 | 0xd0..=0xda) {
        return Ok(None);
    }
    let mut len = [0; 2];
    file.read_exact(&mut len)?;
    let len = u16::from_be_bytes(len)
        .checked_sub(2)
        .ok_or(io::ErrorKind::InvalidData)?;
    let data = file.stream_position()?;
    Ok(Some(Segment { marker, data, len }))
}

/// The EXIF segment, or where one belongs: behind the JFIF header, which must stay first.
fn find(file: &mut (impl Read + Seek)) -> io::Result<Result<(Segment, Vec<u8>), u64>> {
    file.seek(SeekFrom::Start(2))?;
    let mut place = 2;
    while let Some(segment) = next_segment(file)? {
        if segment.marker == APP1 {
            let mut data = vec![0; usize::from(segment.len)];
            file.read_exact(&mut data)?;
            if data.starts_with(EXIF) {
                return Ok(Ok((segment, data)));
            }
        } else if segment.marker == APP0 && place == segment.data - 4 {
            place = segment.end();
        }
        file.seek(SeekFrom::Start(segment.end()))?;
    }
    Ok(Err(place))
}

fn exif_segment(tiff: &[u8]) -> Result<Vec<u8>, String> {
    let len = u16::try_from(EXIF.len() + tiff.len() + 2)
        .map_err(|_| "This picture has no room left to note its rotation".to_owned())?;
    let mut segment = vec![0xff, APP1];
    segment.extend(len.to_be_bytes());
    segment.extend(EXIF);
    segment.extend(tiff);
    Ok(segment)
}

pub(super) fn rotate(file: &mut (impl Read + Seek), turn: Turn) -> Result<Rotated, String> {
    let found = find(file).map_err(|error| match error.kind() {
        io::ErrorKind::UnexpectedEof | io::ErrorKind::InvalidData => DAMAGED.to_owned(),
        _ => message(&error),
    })?;
    let (segment, data) = match found {
        Ok(found) => found,
        Err(offset) => {
            return Ok(Rotated::Splice {
                offset,
                replaced: 0,
                bytes: exif_segment(&exif::only(exif::turned(1, turn)))?,
            });
        }
    };
    let change = exif::rotate(&data[EXIF.len()..], turn).ok_or_else(|| DAMAGED.to_owned())?;
    Ok(match change {
        Change::Value { at, value } => Rotated::Splice {
            offset: segment.data + (EXIF.len() + at) as u64,
            replaced: 2,
            bytes: value.to_vec(),
        },
        Change::Block(tiff) => Rotated::Splice {
            offset: segment.data - 4,
            replaced: u64::from(segment.len) + 4,
            bytes: exif_segment(&tiff)?,
        },
    })
}
