// SPDX-License-Identifier: MIT

//! Framed member stream between the sandboxed archive decoder and the parent.

use std::io::{self, Read, Write};

/// What a stream that ends too soon says, as when the helper is killed.
pub const HELPER_STOPPED: &str = "Reading the archive stopped unexpectedly.";

const MAGIC: &[u8; 8] = b"SFEARC01";
/// Generous enough for any real archive member name or error message, small
/// enough that a malformed/compromised child cannot force a huge allocation.
const MAX_TEXT_BYTES: u32 = 8192;
const HEADER_BYTES: usize = 32;
const NO_MODE: u32 = u32::MAX;
const NO_SIZE: u64 = u64::MAX;

const DIRECTORY: u32 = 0;
const FILE: u32 = 1;
const END: u32 = 2;
const ERROR: u32 = 3;
const SYMLINK: u32 = 4;
const HARD_LINK: u32 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WireTime {
    /// Seconds since 1970 in UTC.
    Unix(i64),
    /// The archiver's wall clock, as if it were UTC. Only the parent knows the user's zone.
    Local(i64),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WireMetadata {
    pub mode: Option<u32>,
    pub modified: Option<WireTime>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure(pub String);

impl Failure {
    pub fn from_io(error: io::Error) -> Self {
        match error
            .get_ref()
            .and_then(|inner| inner.downcast_ref::<Self>())
        {
            Some(failure) => failure.clone(),
            None => Self(error.to_string()),
        }
    }
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self(message)
    }
}

impl From<&str> for Failure {
    fn from(message: &str) -> Self {
        Self(message.to_owned())
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Failure {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkKind {
    Symbolic,
    Hard,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub kind: LinkKind,
    pub name: Vec<u8>,
    pub target: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Record {
    /// Names keep the archive's bytes, which need not be UTF-8.
    Directory(Vec<u8>, WireMetadata),
    /// The size is absent where the archive does not declare one.
    File(Vec<u8>, Option<u64>, WireMetadata),
    Link(Link, WireMetadata),
    End,
    Error(Failure),
}

pub fn write_magic(writer: &mut impl Write) -> io::Result<()> {
    writer.write_all(MAGIC)
}

pub fn read_magic(reader: &mut impl Read) -> io::Result<()> {
    let mut bytes = [0; MAGIC.len()];
    fill(reader, &mut bytes)?;
    if &bytes != MAGIC {
        return Err(invalid("Unknown archive stream format"));
    }
    Ok(())
}

pub fn write_directory(
    writer: &mut impl Write,
    name: &[u8],
    metadata: WireMetadata,
) -> io::Result<()> {
    write_header(writer, DIRECTORY, name, 0, metadata)
}

pub fn write_file_header(
    writer: &mut impl Write,
    name: &[u8],
    size: Option<u64>,
    metadata: WireMetadata,
) -> io::Result<()> {
    write_header(writer, FILE, name, size.unwrap_or(NO_SIZE), metadata)
}

/// The size field holds the length of the target, which follows the name.
pub fn write_link(writer: &mut impl Write, link: &Link, metadata: WireMetadata) -> io::Result<()> {
    if link.target.len() > MAX_TEXT_BYTES as usize {
        return Err(invalid("Archive stream record is too large"));
    }
    let kind = match link.kind {
        LinkKind::Symbolic => SYMLINK,
        LinkKind::Hard => HARD_LINK,
    };
    write_header(writer, kind, &link.name, link.target.len() as u64, metadata)?;
    writer.write_all(&link.target)
}

pub fn write_end(writer: &mut impl Write) -> io::Result<()> {
    write_header(writer, END, b"", 0, WireMetadata::default())
}

pub fn write_error(writer: &mut impl Write, failure: &Failure) -> io::Result<()> {
    write_header(
        writer,
        ERROR,
        failure.0.as_bytes(),
        0,
        WireMetadata::default(),
    )
}

fn write_header(
    writer: &mut impl Write,
    kind: u32,
    text: &[u8],
    size: u64,
    metadata: WireMetadata,
) -> io::Result<()> {
    let length = u32::try_from(text.len())
        .ok()
        .filter(|length| *length <= MAX_TEXT_BYTES)
        .ok_or_else(|| invalid("Archive stream record is too large"))?;
    writer.write_all(&kind.to_le_bytes())?;
    writer.write_all(&length.to_le_bytes())?;
    writer.write_all(&size.to_le_bytes())?;
    let (time_kind, time) = match metadata.modified {
        None => (0u32, 0),
        Some(WireTime::Unix(seconds)) => (1, seconds),
        Some(WireTime::Local(seconds)) => (2, seconds),
    };
    writer.write_all(&metadata.mode.unwrap_or(NO_MODE).to_le_bytes())?;
    writer.write_all(&time_kind.to_le_bytes())?;
    writer.write_all(&time.to_le_bytes())?;
    writer.write_all(text)
}

/// Each body chunk is length-prefixed so a decoder failure before the declared
/// size cannot be mistaken for file contents.
pub fn write_chunk(writer: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
    let length = u32::try_from(bytes.len()).map_err(|_| invalid("Archive chunk is too large"))?;
    writer.write_all(&length.to_le_bytes())?;
    writer.write_all(bytes)
}

pub fn write_file_ok(writer: &mut impl Write) -> io::Result<()> {
    writer.write_all(&0u32.to_le_bytes())?;
    write_trailer(writer, 0, "")
}

pub fn write_file_failed(writer: &mut impl Write, failure: &Failure) -> io::Result<()> {
    writer.write_all(&0u32.to_le_bytes())?;
    write_trailer(writer, 1, &failure.0)
}

/// The framed member reader validates the trailer before reporting EOF to the
/// destination, so failed or truncated members are removed by ExtractionSession.
/// A failed trailer's [`Failure`] is the reported error's inner error.
pub struct FileBody<'a, R> {
    reader: &'a mut R,
    remaining: Option<u64>,
    chunk_remaining: u32,
    finished: bool,
}

impl<'a, R: Read> FileBody<'a, R> {
    pub fn new(reader: &'a mut R, size: Option<u64>) -> Self {
        Self {
            reader,
            remaining: size,
            chunk_remaining: 0,
            finished: false,
        }
    }

    /// Reads the next chunk's length, or the trailer after the last chunk.
    fn next_chunk(&mut self) -> io::Result<()> {
        let mut length = [0; 4];
        fill(self.reader, &mut length)?;
        self.chunk_remaining = u32::from_le_bytes(length);
        if self.chunk_remaining == 0 {
            read_file_trailer(self.reader)?
                .map_err(|failure| io::Error::new(io::ErrorKind::InvalidData, failure))?;
            if self.remaining.is_some_and(|remaining| remaining != 0) {
                return Err(invalid("Archive member is shorter than declared"));
            }
            self.finished = true;
        } else if self
            .remaining
            .is_some_and(|remaining| u64::from(self.chunk_remaining) > remaining)
        {
            return Err(invalid("Archive member is longer than declared"));
        }
        Ok(())
    }
}

impl<R: Read> Read for FileBody<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() || self.finished {
            return Ok(0);
        }
        if self.chunk_remaining == 0 {
            self.next_chunk()?;
            if self.finished {
                return Ok(0);
            }
        }
        let cap = buffer.len().min(self.chunk_remaining as usize);
        let count = self.reader.read(&mut buffer[..cap])?;
        if count == 0 {
            return Err(stopped());
        }
        self.chunk_remaining -= count as u32;
        if let Some(remaining) = &mut self.remaining {
            *remaining -= count as u64;
        }
        Ok(count)
    }
}

fn write_trailer(writer: &mut impl Write, status: u32, message: &str) -> io::Result<()> {
    let bytes = message.as_bytes();
    writer.write_all(&status.to_le_bytes())?;
    writer.write_all(&(bytes.len() as u32).to_le_bytes())?;
    writer.write_all(bytes)
}

pub fn read_record(reader: &mut impl Read) -> io::Result<Record> {
    let mut header = [0; HEADER_BYTES];
    fill(reader, &mut header)?;
    let kind = u32_at(&header, 0);
    let size = u64_at(&header, 8);
    let time = u64_at(&header, 24) as i64;
    let modified = match u32_at(&header, 20) {
        0 if time == 0 => None,
        1 => Some(WireTime::Unix(time)),
        2 => Some(WireTime::Local(time)),
        _ => return Err(invalid("Unknown archive stream time")),
    };
    let metadata = WireMetadata {
        mode: Some(u32_at(&header, 16)).filter(|mode| *mode != NO_MODE),
        modified,
    };
    let text = read_text(reader, u32_at(&header, 4))?;
    let bare = size == 0 && metadata == WireMetadata::default();
    match kind {
        DIRECTORY if size == 0 => Ok(Record::Directory(text, metadata)),
        FILE => Ok(Record::File(
            text,
            (size != NO_SIZE).then_some(size),
            metadata,
        )),
        SYMLINK | HARD_LINK => {
            let kind = if kind == SYMLINK {
                LinkKind::Symbolic
            } else {
                LinkKind::Hard
            };
            let length = u32::try_from(size).unwrap_or(u32::MAX);
            let link = Link {
                kind,
                name: text,
                target: read_text(reader, length)?,
            };
            Ok(Record::Link(link, metadata))
        }
        END if bare && text.is_empty() => Ok(Record::End),
        ERROR if bare => Ok(Record::Error(Failure(message(text)?))),
        _ => Err(invalid("Unknown archive stream record")),
    }
}

pub fn read_file_trailer(reader: &mut impl Read) -> io::Result<Result<(), Failure>> {
    let mut trailer = [0; 8];
    fill(reader, &mut trailer)?;
    let text = message(read_text(reader, u32_at(&trailer, 4))?)?;
    match u32_at(&trailer, 0) {
        0 if text.is_empty() => Ok(Ok(())),
        1 => Ok(Err(Failure(text))),
        _ => Err(invalid("Unknown archive stream trailer")),
    }
}

fn fill(reader: &mut impl Read, buffer: &mut [u8]) -> io::Result<()> {
    reader
        .read_exact(buffer)
        .map_err(|error| match error.kind() {
            io::ErrorKind::UnexpectedEof => stopped(),
            _ => error,
        })
}

fn stopped() -> io::Error {
    io::Error::new(io::ErrorKind::UnexpectedEof, Failure::from(HELPER_STOPPED))
}

fn read_text(reader: &mut impl Read, length: u32) -> io::Result<Vec<u8>> {
    if length > MAX_TEXT_BYTES {
        return Err(invalid("Archive stream record is too large"));
    }
    let mut text = vec![0; length as usize];
    fill(reader, &mut text)?;
    Ok(text)
}

fn message(text: Vec<u8>) -> io::Result<String> {
    String::from_utf8(text).map_err(|_| invalid("Archive stream message is not valid UTF-8"))
}

fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(
        bytes[offset..offset + 4]
            .try_into()
            .expect("fixed wire field"),
    )
}

fn u64_at(bytes: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes(
        bytes[offset..offset + 8]
            .try_into()
            .expect("fixed wire field"),
    )
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[cfg(test)]
mod tests;
