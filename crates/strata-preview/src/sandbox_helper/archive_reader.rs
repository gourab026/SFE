// SPDX-License-Identifier: MIT

#![allow(
    unsafe_code,
    reason = "libarchive has only a C interface; keep it confined to this sandboxed child"
)]

//! libarchive reader used by the sandboxed helper. Only the format and the filter
//! that the file's name calls for are enabled.

use std::{
    ffi::{CStr, CString, c_char, c_int, c_void},
    io::{self, Read, Write},
    os::unix::ffi::OsStrExt,
    path::Path,
    ptr::{self, NonNull},
    sync::Once,
};

use crate::{
    archive_stream::{self as wire, Failure},
    model::ArchiveFormat,
    sandbox::archive_listing::INVALID_ARCHIVE,
};

mod cover;
mod rar_header;
#[cfg(test)]
mod tests;
mod udf;

pub(super) use cover::cover_image;

pub const RAR_ENCRYPTED: &str = "RAR archives with a password can't be opened.";
pub const RAR_SPLIT: &str = "RAR archives split into several parts can't be opened.";
pub const UDF_IMAGE: &str = "This disc image can't be extracted. Mount it to open its files.";
pub const NEEDS_TOO_MUCH_MEMORY: &str = "Opening this archive needs too much memory.";
/// Reasons a preview shows as they are, instead of its generic failure.
pub const REFUSALS: [&str; 4] = [RAR_ENCRYPTED, RAR_SPLIT, UDF_IMAGE, NEEDS_TOO_MUCH_MEMORY];
const UNSUPPORTED_ARCHIVE: &str =
    "This archive uses a compression method or feature that Strata does not support.";
const BUFFER_BYTES: usize = 64 * 1024;

const ARCHIVE_OK: c_int = 0;
const ARCHIVE_EOF: c_int = 1;
const ARCHIVE_WARN: c_int = -20;
const ARCHIVE_FORMAT_BASE_MASK: c_int = 0xff_0000;
const ARCHIVE_FORMAT_CAB: c_int = 0xC_0000;
const ARCHIVE_FORMAT_RAR: c_int = 0xD_0000;
const ARCHIVE_FILTER_NONE: c_int = 0;
const S_IFMT: u32 = 0o170_000;
const S_IFDIR: u32 = 0o040_000;

#[repr(C)]
struct NativeArchive {
    _opaque: [u8; 0],
}

#[repr(C)]
struct NativeEntry {
    _opaque: [u8; 0],
}

// SAFETY: These match the declarations in libarchive 3's archive.h and archive_entry.h.
#[link(name = "archive")]
unsafe extern "C" {
    fn archive_read_new() -> *mut NativeArchive;
    fn archive_read_free(archive: *mut NativeArchive) -> c_int;
    fn archive_read_support_format_raw(archive: *mut NativeArchive) -> c_int;
    fn archive_read_support_format_ar(archive: *mut NativeArchive) -> c_int;
    fn archive_read_support_format_cab(archive: *mut NativeArchive) -> c_int;
    fn archive_read_support_format_iso9660(archive: *mut NativeArchive) -> c_int;
    fn archive_read_support_format_rar(archive: *mut NativeArchive) -> c_int;
    fn archive_read_support_format_rar5(archive: *mut NativeArchive) -> c_int;
    fn archive_read_support_filter_xz(archive: *mut NativeArchive) -> c_int;
    fn archive_read_support_filter_bzip2(archive: *mut NativeArchive) -> c_int;
    fn archive_read_support_filter_zstd(archive: *mut NativeArchive) -> c_int;
    fn archive_read_open_filename(
        archive: *mut NativeArchive,
        path: *const c_char,
        block_size: usize,
    ) -> c_int;
    fn archive_read_next_header(archive: *mut NativeArchive, entry: *mut *mut NativeEntry)
    -> c_int;
    fn archive_read_data(archive: *mut NativeArchive, buffer: *mut c_void, length: usize) -> isize;
    fn archive_filter_code(archive: *mut NativeArchive, index: c_int) -> c_int;
    fn archive_format(archive: *mut NativeArchive) -> c_int;
    fn archive_errno(archive: *mut NativeArchive) -> c_int;
    fn archive_error_string(archive: *mut NativeArchive) -> *const c_char;
    fn archive_entry_pathname(entry: *mut NativeEntry) -> *const c_char;
    fn archive_entry_symlink(entry: *mut NativeEntry) -> *const c_char;
    fn archive_entry_hardlink(entry: *mut NativeEntry) -> *const c_char;
    fn archive_entry_size(entry: *mut NativeEntry) -> i64;
    fn archive_entry_size_is_set(entry: *mut NativeEntry) -> c_int;
    fn archive_entry_mode(entry: *mut NativeEntry) -> libc::mode_t;
    fn archive_entry_mtime(entry: *mut NativeEntry) -> libc::time_t;
    fn archive_entry_mtime_is_set(entry: *mut NativeEntry) -> c_int;
    fn archive_entry_is_encrypted(entry: *mut NativeEntry) -> c_int;
}

struct Member {
    name: Vec<u8>,
    directory: bool,
    size: Option<u64>,
    link: Option<(wire::LinkKind, Vec<u8>)>,
    metadata: wire::WireMetadata,
    encrypted: bool,
}

struct Reader {
    handle: NonNull<NativeArchive>,
    format: ArchiveFormat,
}

impl Drop for Reader {
    fn drop(&mut self) {
        // SAFETY: The handle is owned here and never used again.
        unsafe {
            archive_read_free(self.handle.as_ptr());
        }
    }
}

type Setup = unsafe extern "C" fn(*mut NativeArchive) -> c_int;

/// The TAR types are only decompressed here; the TAR inside goes through the same
/// decoder as every other TAR.
fn setup(format: ArchiveFormat) -> Option<Vec<Setup>> {
    let filter: Setup = match format {
        ArchiveFormat::TarXz | ArchiveFormat::Xz => archive_read_support_filter_xz,
        ArchiveFormat::TarBz2 | ArchiveFormat::Bz2 => archive_read_support_filter_bzip2,
        ArchiveFormat::TarZst | ArchiveFormat::Zst => archive_read_support_filter_zstd,
        ArchiveFormat::Rar => {
            return Some(vec![
                archive_read_support_format_rar,
                archive_read_support_format_rar5,
            ]);
        }
        ArchiveFormat::Iso => return Some(vec![archive_read_support_format_iso9660]),
        ArchiveFormat::Cab => return Some(vec![archive_read_support_format_cab]),
        ArchiveFormat::Ar => return Some(vec![archive_read_support_format_ar]),
        // libarchive does not verify gzip checksums, so SFE's own decoder reads those.
        ArchiveFormat::TarGz | ArchiveFormat::Gz => return None,
        ArchiveFormat::Zip | ArchiveFormat::SevenZ | ArchiveFormat::Tar => return None,
    };
    Some(vec![archive_read_support_format_raw, filter])
}

fn refusal(path: &Path, format: ArchiveFormat) -> Option<&'static str> {
    match format {
        ArchiveFormat::Rar => rar_header::unsupported(path),
        ArchiveFormat::Iso => {
            (udf::is_udf(path) && has_one_file_at_most(path)).then_some(UDF_IMAGE)
        }
        _ => None,
    }
}

/// Windows images keep their files in UDF, and leave only a note for ISO 9660 readers.
fn has_one_file_at_most(image: &Path) -> bool {
    let Ok(mut reader) = Reader::open_unchecked(image, ArchiveFormat::Iso) else {
        return true;
    };
    let mut files = 0;
    while let Ok(Some(member)) = reader.next() {
        files += usize::from(!member.directory);
        if files > 1 {
            return false;
        }
    }
    true
}

/// Without a UTF-8 locale libarchive cannot return the names it converts, such as
/// those of Windows discs.
fn use_utf8_names() {
    static LOCALE: Once = Once::new();
    LOCALE.call_once(|| {
        // SAFETY: The name is NUL-terminated and the returned string is not used.
        unsafe { libc::setlocale(libc::LC_CTYPE, c"C.UTF-8".as_ptr()) };
    });
}

fn is_compressed(format: ArchiveFormat) -> bool {
    format.is_single_file()
        || matches!(
            format,
            ArchiveFormat::TarXz | ArchiveFormat::TarBz2 | ArchiveFormat::TarZst
        )
}

impl Reader {
    fn open(path: &Path, format: ArchiveFormat) -> Result<Self, Failure> {
        if let Some(message) = refusal(path, format) {
            return Err(message.into());
        }
        Self::open_unchecked(path, format)
    }

    fn open_unchecked(path: &Path, format: ArchiveFormat) -> Result<Self, Failure> {
        let setup = setup(format).ok_or("Unknown archive format")?;
        use_utf8_names();
        let path = CString::new(path.as_os_str().as_bytes()).map_err(|error| error.to_string())?;
        // SAFETY: Allocates a new handle or returns null.
        let handle = NonNull::new(unsafe { archive_read_new() })
            .ok_or("Unable to start the archive reader")?;
        let reader = Self { handle, format };
        for enable in setup {
            // A warning means libarchive lacks the decoder and would run an external program.
            // SAFETY: The handle is live and not opened yet.
            if unsafe { enable(reader.raw()) } != ARCHIVE_OK {
                return Err(UNSUPPORTED_ARCHIVE.into());
            }
        }
        // SAFETY: The handle is live and the path is a NUL-terminated string.
        let opened =
            unsafe { archive_read_open_filename(reader.raw(), path.as_ptr(), BUFFER_BYTES) };
        reader.check(opened)?;
        // SAFETY: The handle is live.
        let filter = unsafe { archive_filter_code(reader.raw(), 0) };
        // The raw format would pass a file that is not compressed through as it is.
        if is_compressed(format) && filter == ARCHIVE_FILTER_NONE {
            return Err(INVALID_ARCHIVE.into());
        }
        Ok(reader)
    }

    fn raw(&self) -> *mut NativeArchive {
        self.handle.as_ptr()
    }

    fn check(&self, code: c_int) -> Result<(), Failure> {
        if code == ARCHIVE_OK || code == ARCHIVE_WARN {
            Ok(())
        } else {
            Err(self.failure())
        }
    }

    fn failure(&self) -> Failure {
        // SAFETY: The handle is live.
        if unsafe { archive_errno(self.raw()) } == libc::ENOMEM {
            return NEEDS_TOO_MUCH_MEMORY.into();
        }
        // SAFETY: The handle is live; the string stays valid until the next call on it.
        let message = unsafe { archive_error_string(self.raw()) };
        let message = owned(message).unwrap_or_default();
        let message = String::from_utf8_lossy(&message);
        if message.contains("ncrypt") {
            RAR_ENCRYPTED.into()
        } else {
            INVALID_ARCHIVE.into()
        }
    }

    fn next(&mut self) -> Result<Option<Member>, Failure> {
        let mut entry = ptr::null_mut();
        // SAFETY: The handle is live and the entry pointer is exclusively writable.
        let code = unsafe { archive_read_next_header(self.raw(), &raw mut entry) };
        if code == ARCHIVE_EOF {
            return Ok(None);
        }
        self.check(code)?;
        if entry.is_null() {
            return Err(INVALID_ARCHIVE.into());
        }
        self.member(entry).map(Some)
    }

    fn member(&self, entry: *mut NativeEntry) -> Result<Member, Failure> {
        // SAFETY: The entry stays valid until the next header is read.
        let name = owned(unsafe { archive_entry_pathname(entry) });
        // SAFETY: As above.
        let symlink = owned(unsafe { archive_entry_symlink(entry) });
        // SAFETY: As above.
        let hard_link = owned(unsafe { archive_entry_hardlink(entry) });
        // SAFETY: As above.
        let mode = unsafe { archive_entry_mode(entry) };
        // SAFETY: As above.
        let sized = unsafe { archive_entry_size_is_set(entry) } != 0;
        // SAFETY: As above.
        let size = unsafe { archive_entry_size(entry) };
        // SAFETY: As above.
        let encrypted = unsafe { archive_entry_is_encrypted(entry) } == 1;
        let directory = mode & S_IFMT == S_IFDIR;
        Ok(Member {
            name: name.ok_or(INVALID_ARCHIVE)?,
            directory,
            link: symlink
                .map(|target| (wire::LinkKind::Symbolic, target))
                .or(hard_link.map(|target| (wire::LinkKind::Hard, target))),
            size: sized.then(|| u64::try_from(size).unwrap_or(0)),
            metadata: wire::WireMetadata {
                mode: (mode & S_IFMT != 0).then_some(mode | self.added_permissions(directory)),
                modified: self.modified(entry),
            },
            encrypted,
        })
    }

    /// Files on a disc are read-only, which the extracted copies should not be.
    fn added_permissions(&self, directory: bool) -> u32 {
        match (self.format, directory) {
            (ArchiveFormat::Iso, true) => 0o755,
            (ArchiveFormat::Iso, false) => 0o644,
            _ => 0,
        }
    }

    fn modified(&self, entry: *mut NativeEntry) -> Option<wire::WireTime> {
        // SAFETY: The entry stays valid until the next header is read.
        if unsafe { archive_entry_mtime_is_set(entry) } == 0 {
            return None;
        }
        // SAFETY: As above.
        let seconds = unsafe { archive_entry_mtime(entry) };
        // SAFETY: The handle is live.
        let format = unsafe { archive_format(self.raw()) };
        if matches!(
            format & ARCHIVE_FORMAT_BASE_MASK,
            ARCHIVE_FORMAT_RAR | ARCHIVE_FORMAT_CAB
        ) {
            wall_clock(seconds).map(wire::WireTime::Local)
        } else {
            Some(wire::WireTime::Unix(seconds))
        }
    }

    fn read_data(&mut self, buffer: &mut [u8]) -> Result<usize, Failure> {
        // SAFETY: The handle is live and the buffer is writable for its whole length.
        let count =
            unsafe { archive_read_data(self.raw(), buffer.as_mut_ptr().cast(), buffer.len()) };
        usize::try_from(count).map_err(|_| self.failure())
    }
}

fn owned(text: *const c_char) -> Option<Vec<u8>> {
    if text.is_null() {
        return None;
    }
    // SAFETY: libarchive returns NUL-terminated strings, copied before the next call.
    Some(unsafe { CStr::from_ptr(text) }.to_bytes().to_vec())
}

/// Older RAR archives and CAB files store local time, which libarchive converts with
/// this process's zone. Undo that, so the parent can apply the user's.
fn wall_clock(seconds: libc::time_t) -> Option<i64> {
    let mut fields = std::mem::MaybeUninit::<libc::tm>::uninit();
    // SAFETY: Both pointers are valid for this call.
    if unsafe { libc::localtime_r(&raw const seconds, fields.as_mut_ptr()) }.is_null() {
        return None;
    }
    // SAFETY: localtime_r succeeded and filled every field.
    let mut fields = unsafe { fields.assume_init() };
    // SAFETY: The fields are exclusively borrowed for this call.
    Some(unsafe { libc::timegm(&raw mut fields) })
}

/// The decompressed bytes of a compressed file.
pub struct Decompressed(Reader);

impl Decompressed {
    pub fn open(path: &Path, format: ArchiveFormat) -> Result<Self, String> {
        let mut reader = Reader::open(path, format).map_err(|failure| failure.0)?;
        match reader.next() {
            Ok(Some(_)) => Ok(Self(reader)),
            Ok(None) => Err(INVALID_ARCHIVE.to_owned()),
            Err(failure) => Err(failure.0),
        }
    }
}

impl Read for Decompressed {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.0
            .read_data(buffer)
            .map_err(|failure| io::Error::new(io::ErrorKind::InvalidData, failure))
    }
}

/// Visits each member's name, kind and size without reading its contents.
pub fn for_each_member(
    path: &Path,
    format: ArchiveFormat,
    mut visit: impl FnMut(String, bool, u64) -> Result<(), String>,
) -> Result<(), String> {
    let mut reader = Reader::open(path, format).map_err(|failure| failure.0)?;
    while let Some(member) = reader.next().map_err(|failure| failure.0)? {
        if member.directory && member.name == b"." {
            continue;
        }
        visit(
            String::from_utf8_lossy(&member.name).into_owned(),
            member.directory,
            member.size.unwrap_or(0),
        )?;
    }
    Ok(())
}

pub(super) fn run(
    archive_path: &Path,
    format: ArchiveFormat,
    writer: &mut impl Write,
) -> Result<(), String> {
    wire::write_magic(writer).map_err(|error| error.to_string())?;
    match stream(archive_path, format, writer) {
        Ok(()) => Ok(()),
        Err(failure) => {
            wire::write_error(writer, &failure).map_err(|error| error.to_string())?;
            Err(failure.0)
        }
    }
}

fn stream(
    archive_path: &Path,
    format: ArchiveFormat,
    writer: &mut impl Write,
) -> Result<(), Failure> {
    let mut reader = Reader::open(archive_path, format)?;
    let mut buffer = vec![0; BUFFER_BYTES];
    while let Some(member) = reader.next()? {
        if member.directory {
            wire::write_directory(writer, &member.name, member.metadata)
                .map_err(Failure::from_io)?;
            continue;
        }
        if let Some((kind, target)) = member.link {
            let link = wire::Link {
                kind,
                name: member.name,
                target,
            };
            wire::write_link(writer, &link, member.metadata).map_err(Failure::from_io)?;
            continue;
        }
        wire::write_file_header(writer, &member.name, member.size, member.metadata)
            .map_err(Failure::from_io)?;
        if let Err(failure) = stream_body(&mut reader, &member, &mut buffer, writer)? {
            // The trailer reports this error; a second error record would desynchronize the stream.
            return wire::write_file_failed(writer, &failure).map_err(Failure::from_io);
        }
        wire::write_file_ok(writer).map_err(Failure::from_io)?;
    }
    wire::write_end(writer).map_err(Failure::from_io)
}

/// The outer error is the stream's, the inner one the member's.
fn stream_body(
    reader: &mut Reader,
    member: &Member,
    buffer: &mut [u8],
    writer: &mut impl Write,
) -> Result<Result<(), Failure>, Failure> {
    if member.encrypted {
        return Ok(Err(RAR_ENCRYPTED.into()));
    }
    let mut written = 0u64;
    loop {
        let count = match reader.read_data(buffer) {
            Ok(0) => break,
            Ok(count) => count,
            Err(failure) => return Ok(Err(failure)),
        };
        written += count as u64;
        if member.size.is_some_and(|size| written > size) {
            return Ok(Err(INVALID_ARCHIVE.into()));
        }
        wire::write_chunk(writer, &buffer[..count]).map_err(Failure::from_io)?;
    }
    // libarchive reports some truncated members as a clean end.
    if member.size.is_some_and(|size| written != size) {
        return Ok(Err(INVALID_ARCHIVE.into()));
    }
    Ok(Ok(()))
}
