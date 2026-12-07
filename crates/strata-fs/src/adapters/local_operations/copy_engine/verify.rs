// SPDX-License-Identifier: MIT
//! Verify after copy: a copied file is read back and compared with its source
//! before it gets its metadata, is synced or published, or its source removed.

use std::{
    ffi::OsStr,
    os::fd::{AsFd, AsRawFd, BorrowedFd},
    sync::atomic::{AtomicBool, Ordering},
};

use rustix::{
    fs::{Mode, OFlags},
    io::Errno,
};

use super::{Copy, EntryStat, Failure, FsOps, manifest};

const LARGEST_CHUNK: usize = 1 << 20;
const SMALLEST_CHUNK: usize = 64 * 1024;

impl Copy {
    /// `copied_from` is the source's stat when its copy began, so a source
    /// changed since is reported as changed rather than as a bad copy.
    pub(super) fn verify_copy(
        &self,
        source: BorrowedFd<'_>,
        copied_from: Option<&EntryStat>,
        target: BorrowedFd<'_>,
    ) -> Result<(), Failure> {
        if !self.verify {
            return Ok(());
        }
        // Targets are written through write-only descriptors, owner-readable until
        // their metadata is applied.
        let readable = self.fs.open_path(
            OsStr::new(&format!("/proc/self/fd/{}", target.as_raw_fd())),
            OFlags::RDONLY | OFlags::CLOEXEC,
            Mode::empty(),
        )?;
        let size = copied_from.map_or(0, |stat| stat.size);
        if same_bytes(self.fs, &self.cancelled, (source, readable.as_fd()), size)? {
            return Ok(());
        }
        match copied_from {
            Some(stat) if manifest::changed(stat, &self.fs.stat_fd(source)?) => {
                Err(Failure::Changed)
            }
            _ => Err(Failure::Mismatch),
        }
    }
}

fn same_bytes(
    fs: &dyn FsOps,
    cancelled: &AtomicBool,
    (source, target): (BorrowedFd<'_>, BorrowedFd<'_>),
    size: u64,
) -> Result<bool, Failure> {
    let chunk = usize::try_from(size).map_or(LARGEST_CHUNK, |size| {
        size.clamp(SMALLEST_CHUNK, LARGEST_CHUNK)
    });
    let (mut expected, mut found) = (vec![0; chunk], vec![0; chunk]);
    let mut offset = 0;
    loop {
        if cancelled.load(Ordering::Acquire) {
            return Err(Failure::Cancelled);
        }
        let read = fill(fs, source, &mut expected, offset)?;
        let written = fill(fs, target, &mut found, offset)?;
        if expected[..read] != found[..written] {
            return Ok(false);
        }
        if read < chunk {
            return Ok(true);
        }
        offset += read as u64;
    }
}

/// Reads until `buffer` is full or the file ends.
fn fill(
    fs: &dyn FsOps,
    fd: BorrowedFd<'_>,
    buffer: &mut [u8],
    offset: u64,
) -> Result<usize, Failure> {
    let mut filled = 0;
    while filled < buffer.len() {
        match fs.read_at(fd, &mut buffer[filled..], offset + filled as u64) {
            Ok(0) => break,
            Ok(read) => filled += read,
            Err(Errno::INTR) => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(filled)
}
