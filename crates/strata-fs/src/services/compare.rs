// SPDX-License-Identifier: MIT

//! Compares two files: identical bytes, a line diff for text, or why there is none.

use std::{
    fs::File,
    io::{self, Read},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use similar::TextDiff;

pub const TEXT_LIMIT: u64 = 2 * 1024 * 1024;
pub const SHOWN_LINES: usize = 20_000;
const CHUNK_BYTES: usize = 128 * 1024;
const DIFF_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Debug, PartialEq, Eq)]
pub enum Comparison {
    Identical,
    /// A unified diff with three lines of context, cut at [`SHOWN_LINES`].
    Text {
        patch: String,
        added: usize,
        removed: usize,
        truncated: bool,
    },
    /// The files differ, but one is not UTF-8 text.
    Binary,
    /// The files differ, and one is larger than [`TEXT_LIMIT`].
    TooLarge,
}

/// The names label the diff's two sides. `Ok(None)` when cancelled.
pub fn compare(
    (left, left_name): (&Path, &str),
    (right, right_name): (&Path, &str),
    cancel: &AtomicBool,
) -> io::Result<Option<Comparison>> {
    let (mut left_file, left_size) = open(left)?;
    let (mut right_file, right_size) = open(right)?;
    if left_size == right_size {
        match same_bytes(&mut left_file, &mut right_file, cancel)? {
            None => return Ok(None),
            Some(true) => return Ok(Some(Comparison::Identical)),
            Some(false) => {}
        }
    }
    if left_size.max(right_size) > TEXT_LIMIT {
        return Ok(Some(Comparison::TooLarge));
    }
    let (Some(old), Some(new)) = (read_text(left)?, read_text(right)?) else {
        return Ok(Some(Comparison::Binary));
    };
    Ok(Some(text_comparison(&old, &new, left_name, right_name)))
}

fn open(path: &Path) -> io::Result<(File, u64)> {
    let file = File::open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok((file, metadata.len()))
}

/// `None` when cancelled.
fn same_bytes(left: &mut File, right: &mut File, cancel: &AtomicBool) -> io::Result<Option<bool>> {
    let mut left_buffer = vec![0; CHUNK_BYTES];
    let mut right_buffer = vec![0; CHUNK_BYTES];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let read = fill(left, &mut left_buffer)?;
        if fill(right, &mut right_buffer[..read.max(1)])? != read
            || left_buffer[..read] != right_buffer[..read]
        {
            return Ok(Some(false));
        }
        if read == 0 {
            return Ok(Some(true));
        }
    }
}

/// Reads until `buffer` is full or the file ends.
fn fill(file: &mut File, buffer: &mut [u8]) -> io::Result<usize> {
    let mut filled = 0;
    while filled < buffer.len() {
        match file.read(&mut buffer[filled..])? {
            0 => break,
            read => filled += read,
        }
    }
    Ok(filled)
}

/// `None` for anything that is not UTF-8 without NUL bytes.
fn read_text(path: &Path) -> io::Result<Option<String>> {
    let bytes = std::fs::read(path)?;
    Ok(String::from_utf8(bytes)
        .ok()
        .filter(|text| !text.contains('\0')))
}

fn text_comparison(old: &str, new: &str, left_name: &str, right_name: &str) -> Comparison {
    let diff = TextDiff::configure()
        .timeout(DIFF_TIMEOUT)
        .diff_lines(old, new);
    let (mut added, mut removed) = (0, 0);
    for op in diff.ops() {
        for change in diff.iter_changes(op) {
            match change.tag() {
                similar::ChangeTag::Insert => added += 1,
                similar::ChangeTag::Delete => removed += 1,
                similar::ChangeTag::Equal => {}
            }
        }
    }
    let full = diff
        .unified_diff()
        .context_radius(3)
        .header(left_name, right_name)
        .to_string();
    let lines: Vec<&str> = full.split_inclusive('\n').collect();
    let truncated = lines.len() > SHOWN_LINES;
    Comparison::Text {
        patch: lines[..lines.len().min(SHOWN_LINES)].concat(),
        added,
        removed,
        truncated,
    }
}

#[cfg(test)]
mod tests;
