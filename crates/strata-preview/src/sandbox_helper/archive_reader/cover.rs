// SPDX-License-Identifier: MIT

use std::path::Path;

use super::{BUFFER_BYTES, Reader};
use crate::{
    model::ArchiveFormat,
    sandbox_helper::archive_cover::{MAX_ENTRIES, MAX_IMAGE_BYTES, compare_names, image_name},
};

const TOO_LARGE: &str = "Comic cover exceeds the size limit";

/// The image that sorts first by name, from a RAR comic archive.
pub(in crate::sandbox_helper) fn cover_image(path: &Path) -> Result<Vec<u8>, String> {
    let selected = first_image(path)?;
    let mut reader = open(path)?;
    while let Some(member) = reader.next().map_err(|failure| failure.0)? {
        if member.name == selected {
            if member.encrypted {
                return Err(super::RAR_ENCRYPTED.to_owned());
            }
            return read_image(&mut reader, member.size);
        }
    }
    Err("Comic cover is missing".to_owned())
}

fn open(path: &Path) -> Result<Reader, String> {
    Reader::open(path, ArchiveFormat::Rar).map_err(|failure| failure.0)
}

fn first_image(path: &Path) -> Result<Vec<u8>, String> {
    let mut reader = open(path)?;
    let mut first: Option<(String, Vec<u8>)> = None;
    let mut entries = 0;
    while let Some(member) = reader.next().map_err(|failure| failure.0)? {
        entries += 1;
        if entries > MAX_ENTRIES {
            return Err("Comic archive entry limit exceeded".to_owned());
        }
        let name = String::from_utf8_lossy(&member.name).into_owned();
        if !member.directory
            && member.link.is_none()
            && image_name(&name)
            && first
                .as_ref()
                .is_none_or(|(best, _)| compare_names(&name, best).is_lt())
        {
            first = Some((name, member.name));
        }
    }
    first
        .map(|(_, name)| name)
        .ok_or_else(|| "Comic archive has no bounded image".to_owned())
}

fn read_image(reader: &mut Reader, size: Option<u64>) -> Result<Vec<u8>, String> {
    if size.is_some_and(|size| size > MAX_IMAGE_BYTES) {
        return Err(TOO_LARGE.to_owned());
    }
    let mut image = Vec::new();
    let mut buffer = vec![0; BUFFER_BYTES];
    loop {
        let count = reader.read_data(&mut buffer).map_err(|failure| failure.0)?;
        if count == 0 {
            break;
        }
        if (image.len() + count) as u64 > MAX_IMAGE_BYTES {
            return Err(TOO_LARGE.to_owned());
        }
        image.extend_from_slice(&buffer[..count]);
    }
    if size.is_some_and(|size| size != image.len() as u64) {
        return Err("Comic cover size mismatch".to_owned());
    }
    Ok(image)
}
