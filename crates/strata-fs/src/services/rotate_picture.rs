// SPDX-License-Identifier: MIT

//! Turns a picture file and saves it over the original without risking either.

use std::{
    ffi::OsString,
    fs::{self, File, FileTimes, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    os::unix::fs::{FileExt, MetadataExt, PermissionsExt},
    path::Path,
    sync::Mutex,
    time::{Duration, SystemTime},
};

use rustix::fs::{Access, XattrFlags, access, fgetxattr, flistxattr, fsetxattr};

use super::image_rotation::{self, Rotated, Turn};
use crate::sandbox::Cancellation;

/// Turning the same picture twice in a row must build on the first turn.
static TURNING: Mutex<()> = Mutex::new(());

const ACL: &str = "system.posix_acl_access";

pub fn rotate_picture(path: &Path, turn: Turn) -> Result<(), String> {
    let _turning = TURNING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let path = path.canonicalize().map_err(message)?;
    // Replacing a file needs only a writable folder, so ask for the file itself.
    access(&path, Access::WRITE_OK).map_err(|error| message(error.into()))?;
    let before = fs::metadata(&path).map_err(message)?;
    let rotated = image_rotation::rotate(&path, turn, &Cancellation::default())?;
    save(&path, &before, &rotated).map_err(message)?
}

fn message(error: io::Error) -> String {
    crate::error_text::io_error_message(&error)
}

fn save(path: &Path, before: &fs::Metadata, rotated: &Rotated) -> io::Result<Result<(), String>> {
    if let Rotated::Splice {
        offset,
        replaced,
        bytes,
    } = rotated
        && *replaced == bytes.len() as u64
    {
        let file = OpenOptions::new().read(true).write(true).open(path)?;
        if !unchanged(&file.metadata()?, before) {
            return Ok(Err(changed()));
        }
        file.write_all_at(bytes, *offset)?;
        file.set_times(newer(before))?;
        file.sync_all()?;
        return Ok(Ok(()));
    }
    replace(path, before, rotated)
}

fn replace(
    path: &Path,
    before: &fs::Metadata,
    rotated: &Rotated,
) -> io::Result<Result<(), String>> {
    let folder = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let mut source = File::open(path)?;
    let mut saved = tempfile::Builder::new()
        .prefix(".sfe-rotate-")
        .tempfile_in(folder)?;
    write(&mut source, saved.as_file_mut(), rotated)?;
    keep_attributes(&source, saved.as_file(), before)?;
    saved.as_file().set_times(newer(before))?;
    saved.as_file().sync_all()?;
    if !unchanged(&fs::metadata(path)?, before) {
        return Ok(Err(changed()));
    }
    saved.persist(path).map_err(|error| error.error)?;
    // The picture is saved; a folder that can't be synced doesn't undo that.
    let _ = File::open(folder).and_then(|folder| folder.sync_all());
    Ok(Ok(()))
}

fn write(source: &mut File, saved: &mut File, rotated: &Rotated) -> io::Result<()> {
    match rotated {
        Rotated::Whole(bytes) => saved.write_all(bytes),
        Rotated::Splice {
            offset,
            replaced,
            bytes,
        } => {
            io::copy(&mut Read::by_ref(source).take(*offset), saved)?;
            saved.write_all(bytes)?;
            source.seek(SeekFrom::Start(offset + replaced))?;
            io::copy(source, saved).map(|_| ())
        }
    }
}

/// Owner, colour tags and permissions. Only the permissions have to succeed.
fn keep_attributes(source: &File, saved: &File, before: &fs::Metadata) -> io::Result<()> {
    let _ = std::os::unix::fs::fchown(saved, None, Some(before.gid()));
    let _ = std::os::unix::fs::fchown(saved, Some(before.uid()), None);
    let mut names = attribute_names(source);
    // An access list can take away the write access the other attributes need.
    names.sort_by_key(|name| name == ACL);
    for name in names {
        if let Some(value) = attribute(source, &name) {
            let _ = fsetxattr(saved, &name, &value, XattrFlags::empty());
        }
    }
    saved.set_permissions(fs::Permissions::from_mode(before.mode() & 0o7777))
}

fn attribute_names(file: &File) -> Vec<OsString> {
    use std::os::unix::ffi::OsStringExt;
    let mut names = vec![0; 64 * 1024];
    let len = flistxattr(file, &mut names).unwrap_or(0);
    names[..len]
        .split(|byte| *byte == 0)
        .filter(|name| !name.is_empty())
        .map(|name| OsString::from_vec(name.to_vec()))
        .collect()
}

fn attribute(file: &File, name: &OsString) -> Option<Vec<u8>> {
    let mut value = vec![0; 64 * 1024];
    let len = fgetxattr(file, name, &mut value).ok()?;
    value.truncate(len);
    Some(value)
}

fn unchanged(now: &fs::Metadata, before: &fs::Metadata) -> bool {
    let stamp = |of: &fs::Metadata| {
        (
            (of.dev(), of.ino(), of.len()),
            (of.mtime(), of.mtime_nsec()),
        )
    };
    stamp(now) == stamp(before)
}

fn changed() -> String {
    "The picture changed while it was being rotated, so it was left alone".to_owned()
}

/// Thumbnails are kept by the whole second a file changed, so two turns within one second
/// need different ones.
fn newer(before: &fs::Metadata) -> FileTimes {
    let now = SystemTime::now();
    let modified = before.modified().map_or(now, |modified| {
        modified
            .checked_add(Duration::from_secs(1))
            .map_or(now, |next| next.max(now))
    });
    FileTimes::new().set_modified(modified)
}

#[cfg(test)]
mod tests;
