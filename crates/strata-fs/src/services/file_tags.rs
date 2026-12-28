// SPDX-License-Identifier: MIT

//! File tags in the `user.xdg.tags` extended attribute, comma-separated as KDE's
//! Dolphin writes them, so both file managers see the same tags.

use std::{io, os::fd::OwnedFd, path::Path};

use rustix::{
    fs::{AtFlags, CWD, FileType, Mode, OFlags, Stat, XattrFlags},
    io::Errno,
};

pub const ATTRIBUTE: &str = "user.xdg.tags";
pub const MAX_TAG_CHARS: usize = 64;
pub const MAX_TAGS: usize = 32;
const VALUE_LIMIT: usize = 4096;

pub mod colours;
pub mod index;
pub mod note;
pub use colours::{ColourSet, TagColour};

/// Why typed text cannot become a tag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TagInput {
    Empty,
    HasSeparator,
    TooLong,
}

#[derive(Debug)]
pub enum TagError {
    /// The filesystem stores no extended attributes, such as FAT or some network shares.
    Unsupported,
    /// Permission denied, or a read-only filesystem.
    Denied,
    /// Only regular files and folders are tagged; links and devices are refused.
    NotAFileOrFolder,
    TooMany,
    Io(io::Error),
}

impl From<Errno> for TagError {
    fn from(errno: Errno) -> Self {
        match errno {
            Errno::NOTSUP => Self::Unsupported,
            Errno::ACCESS | Errno::PERM | Errno::ROFS => Self::Denied,
            Errno::LOOP => Self::NotAFileOrFolder,
            Errno::RANGE | Errno::TOOBIG => Self::TooMany,
            errno => Self::Io(errno.into()),
        }
    }
}

/// Trims typed text into a tag.
pub fn clean(text: &str) -> Result<String, TagInput> {
    let tag = text.trim();
    if tag.is_empty() {
        Err(TagInput::Empty)
    } else if tag.chars().any(|c| c == ',' || c.is_control()) {
        Err(TagInput::HasSeparator)
    } else if tag.chars().count() > MAX_TAG_CHARS {
        Err(TagInput::TooLong)
    } else {
        Ok(tag.to_owned())
    }
}

/// Reads an attribute value: comma-separated, blanks and repeats dropped.
pub fn parse(value: &[u8]) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    for tag in String::from_utf8_lossy(value).split(',') {
        let tag = tag.trim();
        if !tag.is_empty() && !tags.iter().any(|known| known == tag) {
            tags.push(tag.to_owned());
        }
    }
    tags
}

pub fn join(tags: &[String]) -> String {
    tags.join(",")
}

pub fn read(path: &Path) -> Result<Vec<String>, TagError> {
    let fd = open(path)?;
    let mut value = vec![0; VALUE_LIMIT];
    match rustix::fs::fgetxattr(&fd, ATTRIBUTE, &mut value[..]) {
        Ok(length) => Ok(parse(&value[..length])),
        Err(Errno::NODATA) => Ok(Vec::new()),
        Err(errno) => Err(errno.into()),
    }
}

/// Stores `tags`, removing the attribute when there are none.
pub fn write(path: &Path, tags: &[String]) -> Result<(), TagError> {
    if tags.len() > MAX_TAGS {
        return Err(TagError::TooMany);
    }
    let fd = open(path)?;
    let result = if tags.is_empty() {
        rustix::fs::fremovexattr(&fd, ATTRIBUTE).or_else(|errno| match errno {
            Errno::NODATA => Ok(()),
            errno => Err(errno),
        })
    } else {
        rustix::fs::fsetxattr(&fd, ATTRIBUTE, join(tags).as_bytes(), XattrFlags::empty())
    };
    result.map_err(TagError::from)
}

/// Opens a regular file or folder without following a link; the type is checked
/// before opening so a device or FIFO is never opened.
fn open(path: &Path) -> Result<OwnedFd, TagError> {
    let before = rustix::fs::statat(CWD, path, AtFlags::SYMLINK_NOFOLLOW)?;
    if !is_file_or_folder(&before) {
        return Err(TagError::NotAFileOrFolder);
    }
    let fd = rustix::fs::open(
        path,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOCTTY,
        Mode::empty(),
    )?;
    let opened = rustix::fs::fstat(&fd)?;
    if !is_file_or_folder(&opened)
        || (opened.st_dev, opened.st_ino) != (before.st_dev, before.st_ino)
    {
        return Err(TagError::NotAFileOrFolder);
    }
    Ok(fd)
}

fn is_file_or_folder(stat: &Stat) -> bool {
    matches!(
        FileType::from_raw_mode(stat.st_mode),
        FileType::RegularFile | FileType::Directory
    )
}

#[cfg(test)]
mod tests;
