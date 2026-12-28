// SPDX-License-Identifier: MIT

//! A note on a file, in the attribute KDE's Dolphin keeps its comments in.

use std::path::Path;

use rustix::{fs::XattrFlags, io::Errno};

use super::{TagError, open};

pub const ATTRIBUTE: &str = "user.xdg.comment";
pub const MAX_NOTE_CHARS: usize = 2_000;
/// The kernel's own limit for one attribute.
const VALUE_LIMIT: usize = 64 * 1024;

pub fn read(path: &Path) -> Result<String, TagError> {
    let fd = open(path)?;
    let mut value = vec![0; VALUE_LIMIT];
    match rustix::fs::fgetxattr(&fd, ATTRIBUTE, &mut value[..]) {
        Ok(length) => Ok(String::from_utf8_lossy(&value[..length]).into_owned()),
        Err(Errno::NODATA) => Ok(String::new()),
        Err(errno) => Err(errno.into()),
    }
}

/// Stores `note`, removing the attribute when it is blank.
pub fn write(path: &Path, note: &str) -> Result<(), TagError> {
    if note.chars().count() > MAX_NOTE_CHARS {
        return Err(TagError::TooMany);
    }
    let fd = open(path)?;
    let result = if note.trim().is_empty() {
        rustix::fs::fremovexattr(&fd, ATTRIBUTE).or_else(|errno| match errno {
            Errno::NODATA => Ok(()),
            errno => Err(errno),
        })
    } else {
        rustix::fs::fsetxattr(&fd, ATTRIBUTE, note.as_bytes(), XattrFlags::empty())
    };
    result.map_err(|errno| match errno {
        // Some file systems have only a few kilobytes for a file's attributes.
        Errno::NOSPC | Errno::DQUOT => TagError::TooMany,
        errno => errno.into(),
    })
}
