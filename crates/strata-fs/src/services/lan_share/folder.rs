// SPDX-License-Identifier: MIT

//! Packs a chosen folder into one zip for the phone. The zip is an unnamed
//! file in the cache folder: nothing else can open it, and it disappears when
//! the share that holds it ends. Links, pipes and devices inside the folder
//! are left out, so the zip holds only what the folder itself contains.

use std::{
    fs::{self, DirBuilder, File},
    io::{self, Read, Write},
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

/// Under 4 GiB, so the zip never needs 64-bit offsets.
pub const MAX_BYTES: u64 = 3 * 1024 * 1024 * 1024;
pub const MAX_ENTRIES: usize = 10_000;
/// Kept free on the cache drive after the zip is written.
const SPARE: u64 = 256 * 1024 * 1024;
const COPY_CHUNK: usize = 1024 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum PackError {
    TooLarge,
    NoSpace,
    Cancelled,
    Io(String),
}

impl From<io::Error> for PackError {
    fn from(error: io::Error) -> Self {
        Self::Io(error.to_string())
    }
}

impl From<zip::result::ZipError> for PackError {
    fn from(error: zip::result::ZipError) -> Self {
        Self::Io(error.to_string())
    }
}

/// One thing inside the folder, by its path below it; `size` is `None` for a folder.
struct Item {
    relative: PathBuf,
    size: Option<u64>,
}

/// The name the phone sees: the folder's own name with `.zip`.
pub(super) fn zip_name(folder: &Path) -> String {
    format!("{}.zip", root_name(folder))
}

/// Writes `folder` as a zip into an unnamed file under `scratch`. Files are
/// stored as they are (photos and videos are already compressed).
pub(super) fn pack(folder: &Path, scratch: &Path, cancel: &AtomicBool) -> Result<File, PackError> {
    let items = survey(folder, cancel)?;
    let total: u64 = items.iter().filter_map(|item| item.size).sum();
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(scratch)?;
    let file = tempfile::tempfile_in(scratch)?;
    let free = rustix::fs::fstatvfs(&file)
        .map(|stats| stats.f_bavail.saturating_mul(stats.f_frsize))
        .map_err(io::Error::from)?;
    if free < total.saturating_add(SPARE) {
        return Err(PackError::NoSpace);
    }
    let root = root_name(folder);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let mut writer = ZipWriter::new(file);
    writer.add_directory(format!("{root}/"), options.unix_permissions(0o755))?;
    for item in &items {
        if cancel.load(Ordering::Relaxed) {
            return Err(PackError::Cancelled);
        }
        let name = format!("{root}/{}", entry_name(&item.relative));
        match item.size {
            None => writer.add_directory(format!("{name}/"), options.unix_permissions(0o755))?,
            Some(size) => {
                // Unreadable files are left out rather than failing the folder.
                let Some(source) = open_regular(&folder.join(&item.relative)) else {
                    continue;
                };
                writer.start_file(name, options.unix_permissions(0o644))?;
                copy(&mut source.take(size), &mut writer, cancel)?;
            }
        }
    }
    Ok(writer.finish()?)
}

/// Every folder and regular file below `folder`, without following links.
fn survey(folder: &Path, cancel: &AtomicBool) -> Result<Vec<Item>, PackError> {
    let mut items = Vec::new();
    let mut total = 0_u64;
    let mut pending = vec![PathBuf::new()];
    while let Some(relative) = pending.pop() {
        let entries = match fs::read_dir(folder.join(&relative)) {
            Ok(entries) => entries,
            Err(error) if relative.as_os_str().is_empty() => return Err(error.into()),
            Err(_) => continue,
        };
        let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
        entries.sort_by_key(fs::DirEntry::file_name);
        for entry in entries {
            if cancel.load(Ordering::Relaxed) {
                return Err(PackError::Cancelled);
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let child = relative.join(entry.file_name());
            if kind.is_dir() {
                items.push(Item {
                    relative: child.clone(),
                    size: None,
                });
                pending.push(child);
            } else if kind.is_file() {
                let size = entry.metadata().map_or(0, |metadata| metadata.len());
                total = total.saturating_add(size);
                items.push(Item {
                    relative: child,
                    size: Some(size),
                });
            }
            if items.len() > MAX_ENTRIES || total > MAX_BYTES {
                return Err(PackError::TooLarge);
            }
        }
    }
    Ok(items)
}

/// Opens a regular file without following a link put in its place, and
/// without waiting on a pipe.
fn open_regular(path: &Path) -> Option<File> {
    use rustix::fs::{Mode, OFlags};
    let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW | OFlags::NONBLOCK;
    let file = File::from(rustix::fs::open(path, flags, Mode::empty()).ok()?);
    file.metadata().ok()?.is_file().then_some(file)
}

fn copy(
    source: &mut impl Read,
    target: &mut impl Write,
    cancel: &AtomicBool,
) -> Result<(), PackError> {
    let mut buffer = vec![0; COPY_CHUNK];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(PackError::Cancelled);
        }
        let read = match source.read(&mut buffer) {
            Ok(0) => return Ok(()),
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error.into()),
        };
        target.write_all(&buffer[..read])?;
    }
}

fn root_name(folder: &Path) -> String {
    folder.file_name().map_or_else(
        || "Folder".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// Path parts joined with `/`, as zip requires.
fn entry_name(relative: &Path) -> String {
    relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

#[cfg(test)]
mod tests;
