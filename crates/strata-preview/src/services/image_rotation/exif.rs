// SPDX-License-Identifier: MIT

//! The orientation in an EXIF block, which is a small TIFF file.

use super::Turn;

const ORIENTATION: u16 = 0x0112;
const SHORT: u16 = 3;
const ENTRY: usize = 12;

#[derive(Clone, Copy)]
enum Order {
    Little,
    Big,
}

impl Order {
    fn u16(self, bytes: [u8; 2]) -> u16 {
        match self {
            Self::Little => u16::from_le_bytes(bytes),
            Self::Big => u16::from_be_bytes(bytes),
        }
    }

    fn u32(self, bytes: [u8; 4]) -> u32 {
        match self {
            Self::Little => u32::from_le_bytes(bytes),
            Self::Big => u32::from_be_bytes(bytes),
        }
    }

    fn short(self, value: u16) -> [u8; 2] {
        match self {
            Self::Little => value.to_le_bytes(),
            Self::Big => value.to_be_bytes(),
        }
    }

    fn long(self, value: u32) -> [u8; 4] {
        match self {
            Self::Little => value.to_le_bytes(),
            Self::Big => value.to_be_bytes(),
        }
    }

    /// One directory entry holding `orientation`.
    fn entry(self, orientation: u16) -> [u8; ENTRY] {
        let mut entry = [0; ENTRY];
        entry[..2].copy_from_slice(&self.short(ORIENTATION));
        entry[2..4].copy_from_slice(&self.short(SHORT));
        entry[4..8].copy_from_slice(&self.long(1));
        entry[8..10].copy_from_slice(&self.short(orientation));
        entry
    }
}

struct Directory<'a> {
    order: Order,
    entries: &'a [u8],
    /// Where the entries start.
    at: usize,
    next: [u8; 4],
}

fn bytes_at<const N: usize>(tiff: &[u8], at: usize) -> Option<[u8; N]> {
    tiff.get(at..at.checked_add(N)?)?.try_into().ok()
}

fn directory(tiff: &[u8]) -> Option<Directory<'_>> {
    let order = match tiff.get(..2)? {
        b"II" => Order::Little,
        b"MM" => Order::Big,
        _ => return None,
    };
    if order.u16(bytes_at(tiff, 2)?) != 42 {
        return None;
    }
    let start = usize::try_from(order.u32(bytes_at(tiff, 4)?)).ok()?;
    let count = usize::from(order.u16(bytes_at(tiff, start)?));
    let at = start.checked_add(2)?;
    let end = at.checked_add(count.checked_mul(ENTRY)?)?;
    Some(Directory {
        order,
        entries: tiff.get(at..end)?,
        at,
        next: bytes_at(tiff, end)?,
    })
}

/// How a picture shown with `orientation` (1 to 8) is shown after `turn`.
pub(super) fn turned(orientation: u16, turn: Turn) -> u16 {
    match (orientation, turn) {
        (2, Turn::Right) | (4, Turn::Left) => 7,
        (7, Turn::Right) | (5, Turn::Left) => 4,
        (4, Turn::Right) | (2, Turn::Left) => 5,
        (5, Turn::Right) | (7, Turn::Left) => 2,
        (6, Turn::Right) | (8, Turn::Left) => 3,
        (3, Turn::Right) | (1, Turn::Left) => 8,
        (8, Turn::Right) | (6, Turn::Left) => 1,
        // Readers show an unknown value upright.
        (3, Turn::Left) => 6,
        (_, Turn::Right) => 6,
        (_, Turn::Left) => 8,
    }
}

pub(super) enum Change {
    /// The two bytes at `at` become `value`.
    Value { at: usize, value: [u8; 2] },
    /// The block had no orientation; this one does.
    Block(Vec<u8>),
}

pub(super) fn rotate(tiff: &[u8], turn: Turn) -> Option<Change> {
    let directory = directory(tiff)?;
    let order = directory.order;
    match orientation_entry(&directory) {
        Some((at, entry)) => {
            let known = order.u16(bytes_at(entry, 2)?) == SHORT;
            if !known {
                return None;
            }
            let value = order.short(turned(order.u16(bytes_at(entry, 8)?), turn));
            Some(Change::Value { at: at + 8, value })
        }
        None => with_orientation(tiff, &directory, turned(1, turn)).map(Change::Block),
    }
}

fn orientation_entry<'a>(directory: &Directory<'a>) -> Option<(usize, &'a [u8; ENTRY])> {
    directory
        .entries
        .as_chunks::<ENTRY>()
        .0
        .iter()
        .enumerate()
        .find(|(_, entry)| directory.order.u16([entry[0], entry[1]]) == ORIENTATION)
        .map(|(index, entry)| (directory.at + index * ENTRY, entry))
}

/// Adds a directory at the end and points the header at it. Nothing else moves, because
/// camera makers' own notes hold offsets that nobody else can correct.
fn with_orientation(tiff: &[u8], directory: &Directory<'_>, orientation: u16) -> Option<Vec<u8>> {
    let order = directory.order;
    let mut block = tiff.to_vec();
    if !block.len().is_multiple_of(2) {
        block.push(0);
    }
    let start = u32::try_from(block.len()).ok()?;
    let count = u16::try_from(directory.entries.len() / ENTRY + 1).ok()?;
    let mut entries: Vec<&[u8; ENTRY]> = directory.entries.as_chunks().0.iter().collect();
    let added = order.entry(orientation);
    let place = entries
        .iter()
        .position(|entry| order.u16([entry[0], entry[1]]) > ORIENTATION)
        .unwrap_or(entries.len());
    entries.insert(place, &added);
    block.extend(order.short(count));
    block.extend(entries.into_iter().flatten());
    block.extend(directory.next);
    block[4..8].copy_from_slice(&order.long(start));
    Some(block)
}

/// A block that holds only `orientation`.
pub(super) fn only(orientation: u16) -> Vec<u8> {
    let order = Order::Big;
    let mut block = b"MM\0*\0\0\0\x08\0\x01".to_vec();
    block.extend(order.entry(orientation));
    block.extend([0; 4]);
    block
}

/// The block of a picture whose pixels now have the right side up.
pub(crate) fn upright(tiff: &[u8]) -> Vec<u8> {
    let mut block = tiff.to_vec();
    if let Some(directory) = directory(tiff)
        && let Some((at, _)) = orientation_entry(&directory)
    {
        let value = directory.order.short(1);
        block[at + 8..at + 10].copy_from_slice(&value);
    }
    block
}
