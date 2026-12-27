// SPDX-License-Identifier: MIT

//! Quarter turns that lose nothing. A JPEG keeps its picture data and only says it is shown
//! turned; a PNG is turned pixel by pixel in the sandbox and saved again without loss.

use std::{fs, io, path::Path};

use crate::sandbox::{self, Cancellation, MediaPreviewBackend, ParseOperation};

mod exif;
mod jpeg;

pub(crate) use exif::upright;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum Turn {
    Left,
    Right,
}

impl Turn {
    pub fn opposite(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }

    pub(crate) fn argument(self) -> i32 {
        match self {
            Self::Left => 0,
            Self::Right => 1,
        }
    }

    pub(crate) fn from_argument(value: &str) -> Option<Self> {
        match value {
            "0" => Some(Self::Left),
            "1" => Some(Self::Right),
            _ => None,
        }
    }
}

/// What turning a picture changes in its file.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Rotated {
    /// `bytes` take the place of the `replaced` bytes at `offset`.
    Splice {
        offset: u64,
        replaced: u64,
        bytes: Vec<u8>,
    },
    Whole(Vec<u8>),
}

/// Whether a picture with this name can be turned without losing quality.
pub fn is_rotatable(name: &Path) -> bool {
    name.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            ["jpg", "jpeg", "jpe", "png"].contains(&extension.to_ascii_lowercase().as_str())
        })
}

pub fn rotate(path: &Path, turn: Turn, cancelled: &Cancellation) -> Result<Rotated, String> {
    use super::image_conversion::{ImageKind, detect};
    match detect(path) {
        Some(ImageKind::Jpeg) => {
            let file = fs::File::open(path).map_err(|error| message(&error))?;
            jpeg::rotate(&mut io::BufReader::new(file), turn)
        }
        Some(ImageKind::Png) => sandbox::parse(
            path,
            ParseOperation::RotatePng,
            turn.argument(),
            MediaPreviewBackend::Software,
            cancelled,
        )
        .map(|output| Rotated::Whole(output.data)),
        _ => Err("Only JPEG and PNG pictures can be rotated".to_owned()),
    }
}

fn message(error: &io::Error) -> String {
    crate::error_text::io_error_message(error)
}

#[cfg(test)]
mod tests;
