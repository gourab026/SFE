// SPDX-License-Identifier: MIT
//! Verify after copy: a copied file is read back and compared with its source
//! before it gets its metadata, is synced or published, or its source removed.

use std::{
    ffi::OsStr,
    os::fd::{AsFd, AsRawFd, BorrowedFd},
    sync::atomic::Ordering,
};

use rustix::{
    fs::{Mode, OFlags},
    io::Errno,
};

use super::{Copy, EntryStat, Failure, FsOps, manifest};
use crate::adapters::local_operations::progress::BYTE_PROGRESS_MIN_FILE_SIZE;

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
        let size = copied_from.map_or(0, |stat| stat.size);
        if self.same_bytes((source, target), size, &mut |_| {})? {
            return Ok(());
        }
        match copied_from {
            Some(stat) if manifest::changed(stat, &self.fs.stat_fd(source)?) => {
                Err(Failure::Changed)
            }
            _ => Err(Failure::Mismatch),
        }
    }

    /// `each` gets the bytes both hold, in order.
    pub(super) fn same_bytes(
        &self,
        (source, target): (BorrowedFd<'_>, BorrowedFd<'_>),
        size: u64,
        each: &mut dyn FnMut(&[u8]),
    ) -> Result<bool, Failure> {
        // Targets are written through write-only descriptors, owner-readable until
        // their metadata is applied.
        let target = self.fs.open_path(
            OsStr::new(&format!("/proc/self/fd/{}", target.as_raw_fd())),
            OFlags::RDONLY | OFlags::CLOEXEC,
            Mode::empty(),
        )?;
        let chunk = usize::try_from(size).map_or(LARGEST_CHUNK, |size| {
            size.clamp(SMALLEST_CHUNK, LARGEST_CHUNK)
        });
        let (mut expected, mut found) = (vec![0; chunk], vec![0; chunk]);
        let mut offset = 0;
        let mut check = Check::new(source, size);
        loop {
            self.progress.wait_while_paused();
            if self.cancelled.load(Ordering::Acquire) {
                return Err(Failure::Cancelled);
            }
            if let Some(shown) = check.as_mut().and_then(|check| check.at(offset)) {
                self.progress.show_check(shown);
            }
            let read = fill(self.fs, source, &mut expected, offset)?;
            let written = fill(self.fs, target.as_fd(), &mut found, offset)?;
            if expected[..read] != found[..written] {
                return Ok(false);
            }
            each(&expected[..read]);
            if read < chunk {
                return Ok(true);
            }
            offset += read as u64;
        }
    }
}

/// Tells how far the check of a large file is, as its bytes were counted when they were copied.
struct Check {
    name: String,
    size: u64,
    shown: Option<usize>,
}

impl Check {
    fn new(source: BorrowedFd<'_>, size: u64) -> Option<Self> {
        if size < BYTE_PROGRESS_MIN_FILE_SIZE {
            return None;
        }
        let path = std::fs::read_link(format!("/proc/self/fd/{}", source.as_raw_fd())).ok()?;
        Some(Self {
            name: path.file_name()?.to_string_lossy().into_owned(),
            size,
            shown: None,
        })
    }

    /// The text for `offset`, where it differs from the last one.
    fn at(&mut self, offset: u64) -> Option<String> {
        let percent = u128::from(offset) * 100 / u128::from(self.size);
        let percent = usize::try_from(percent).unwrap_or(100).min(100);
        if self.shown.replace(percent) == Some(percent) {
            return None;
        }
        let text = rust_i18n::t!(
            "Checking “%{name}”: %{percent}",
            name = self.name,
            percent = crate::i18n::percent(percent)
        );
        Some(text.into_owned())
    }
}

/// Reads until `buffer` is full or the file ends.
pub(super) fn fill(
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
