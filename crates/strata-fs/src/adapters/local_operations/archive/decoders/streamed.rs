// SPDX-License-Identifier: MIT

//! Feeds members decoded by the sandboxed libarchive helper through the shared
//! extraction session.

use super::super::{
    ArchiveError, archive_failed,
    extraction::{ArchiveOutcome, ExtractionSession, MemberContent, MemberMetadata},
};
use super::{TarInput, extract_tar_input, member_mode, unix_seconds};
use crate::{
    archive_stream::{Failure, WireMetadata, WireTime},
    sandbox::archive::{Member, stream_archive},
    services::ArchiveFormat,
};
use std::{
    ffi::OsStr,
    io::Read,
    os::unix::ffi::OsStrExt,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::SystemTime,
};

#[cfg(test)]
mod tests;

type Extracted = Result<ArchiveOutcome<Option<String>>, ArchiveError>;

/// Extracts a format that only libarchive reads. `stem` names the contents of a
/// compressed file, which stores no name of its own.
pub(in crate::adapters::local_operations::archive) fn extract_with_libarchive(
    archive_path: &Path,
    format: ArchiveFormat,
    stem: &str,
    session: ExtractionSession<'_>,
    cancelled: &AtomicBool,
) -> Extracted {
    match format {
        ArchiveFormat::TarXz | ArchiveFormat::TarBz2 | ArchiveFormat::TarZst => {
            extract_compressed_tar(archive_path, format, session, cancelled)
        }
        _ => {
            let stem = format.is_single_file().then_some(stem.as_bytes());
            extract_members(archive_path, format, stem, session, cancelled)
        }
    }
}

fn extract_members(
    archive_path: &Path,
    format: ArchiveFormat,
    stem: Option<&[u8]>,
    mut session: ExtractionSession<'_>,
    cancelled: &AtomicBool,
) -> Extracted {
    session.record_hard_link_targets();
    // The stream's callback errors carry only text; retain the structured kind separately.
    let mut member_error = None;
    let outcome = stream_archive(archive_path, format, cancelled, |name, member, metadata| {
        let name = stem.unwrap_or(name);
        extract_streamed_member(&mut session, name, member, metadata, cancelled).map_err(|error| {
            let message = error.to_string();
            member_error = Some(error);
            message
        })
    });
    let result = outcome.map_err(|failure| stream_error(failure, member_error, cancelled));
    session.finish(result, Vec::new)
}

fn extract_streamed_member(
    session: &mut ExtractionSession<'_>,
    name: &[u8],
    member: Member<'_>,
    metadata: WireMetadata,
    cancelled: &AtomicBool,
) -> Result<(), ArchiveError> {
    let metadata = member_metadata(metadata, matches!(member, Member::Directory));
    let mut body;
    let content = match member {
        Member::Directory => MemberContent::Directory,
        Member::Symlink(target) => MemberContent::Symlink(target),
        Member::HardLink(target) => MemberContent::HardLink(Path::new(OsStr::from_bytes(target))),
        Member::File { size, body: reader } => {
            body = MemberBody { reader, cancelled };
            MemberContent::File(&mut body, size)
        }
    };
    session.extract_member(OsStr::from_bytes(name), content, metadata)
}

/// The helper decompresses only; the TAR inside is read here like any other.
fn extract_compressed_tar(
    archive_path: &Path,
    format: ArchiveFormat,
    session: ExtractionSession<'_>,
    cancelled: &AtomicBool,
) -> Extracted {
    let mut session = Some(session);
    let mut extracted = None;
    let outcome = stream_archive(archive_path, format, cancelled, |_, member, _| {
        let (Some(session), Member::File { body, .. }) = (session.take(), member) else {
            return Err(super::INVALID_ARCHIVE.to_owned());
        };
        let mut body = MemberBody {
            reader: body,
            cancelled,
        };
        let result = extract_tar_input(TarInput::Decompressed(&mut body), session, cancelled);
        let stopped = match &result {
            Ok(ArchiveOutcome::Completed(_)) => Ok(()),
            Ok(ArchiveOutcome::Cancelled { .. }) => Err("Operation cancelled".to_owned()),
            Err(error) => Err(error.to_string()),
        };
        extracted = Some(result);
        stopped
    });
    match (extracted, outcome) {
        (Some(extracted), _) => extracted,
        (None, Err(failure)) => Err(stream_error(failure, None, cancelled)),
        (None, Ok(())) => Err(super::invalid_archive()),
    }
}

/// Gives a failed read its [`ArchiveError`], which cancelling also causes.
struct MemberBody<'a> {
    reader: &'a mut dyn Read,
    cancelled: &'a AtomicBool,
}

impl Read for MemberBody<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        self.reader.read(buffer).map_err(|error| {
            if self.cancelled.load(Ordering::Relaxed) {
                return std::io::Error::other(ArchiveError::Cancelled);
            }
            match error
                .get_ref()
                .and_then(|inner| inner.downcast_ref::<Failure>())
            {
                Some(failure) => std::io::Error::new(error.kind(), archive_error(failure)),
                None => error,
            }
        })
    }
}

/// The helper has no locale, so its fixed English messages are translated here.
fn archive_error(failure: &Failure) -> ArchiveError {
    archive_failed(crate::i18n::tr(&failure.0))
}

/// A link's mode must not be applied to what it points to.
fn member_metadata(metadata: WireMetadata, directory: bool) -> MemberMetadata {
    MemberMetadata {
        mode: member_mode(metadata.mode, directory),
        modified: metadata.modified.and_then(|time| match time {
            WireTime::Unix(seconds) => unix_seconds(seconds),
            WireTime::Local(seconds) => local_time(seconds),
        }),
    }
}

/// Reads a wall-clock time, given as if it were UTC, in the user's time zone.
fn local_time(seconds: i64) -> Option<SystemTime> {
    let clock = glib::DateTime::from_unix_utc(seconds).ok()?;
    let local = glib::DateTime::from_local(
        clock.year(),
        clock.month(),
        clock.day_of_month(),
        clock.hour(),
        clock.minute(),
        clock.seconds(),
    )
    .ok()?;
    unix_seconds(local.to_unix())
}

// The child cannot observe the cancellation flag; only the parent classifies it.
fn stream_error(
    failure: Failure,
    member_error: Option<ArchiveError>,
    cancelled: &AtomicBool,
) -> ArchiveError {
    if cancelled.load(Ordering::Relaxed) {
        ArchiveError::Cancelled
    } else {
        member_error.unwrap_or_else(|| archive_error(&failure))
    }
}
