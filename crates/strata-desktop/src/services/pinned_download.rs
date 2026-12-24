// SPDX-License-Identifier: MIT

//! Downloads of files pinned by URL, exact size and SHA-256. Requests use HTTPS only,
//! redirects included, and a file is kept only once its size and hash match.

use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use sha2::{Digest, Sha256};

use super::download_agent::{CancelCheck, DownloadTimeouts, https_download_agent};

/// What a download must match.
#[derive(Clone, Copy, Debug)]
pub struct Pin<'a> {
    pub url: &'a str,
    pub size: u64,
    pub sha256: &'a str,
}

/// Stops a download from any thread.
#[derive(Clone, Debug, Default)]
pub struct DownloadCancel(Arc<AtomicBool>);

impl DownloadCancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }
}

impl CancelCheck for DownloadCancel {
    fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

#[derive(Debug)]
pub enum DownloadError {
    Cancelled,
    /// The server could not be reached or the transfer broke; the detail is translated.
    Network(String),
    /// The file differs from its pin.
    Mismatch,
    Io(io::Error),
}

impl From<io::Error> for DownloadError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

pub fn agent(cancel: &DownloadCancel) -> ureq::Agent {
    https_download_agent(DownloadTimeouts::default(), cancel)
}

/// Downloads `pin` to `destination`, through a temporary file beside it. `progress`
/// receives the bytes received so far.
pub fn fetch(
    agent: &ureq::Agent,
    pin: Pin<'_>,
    destination: &Path,
    cancel: &DownloadCancel,
    progress: &mut dyn FnMut(u64),
) -> Result<(), DownloadError> {
    let network = |detail: String| {
        if cancel.is_cancelled() {
            DownloadError::Cancelled
        } else {
            DownloadError::Network(detail)
        }
    };
    let mut response = agent
        .get(pin.url)
        .header("User-Agent", "strata-file-manager")
        // Pins are of the raw bytes, and a compressed reply announces its compressed length.
        .header("Accept-Encoding", "identity")
        .call()
        .map_err(|error| {
            network(crate::services::network_error::NetworkError::from_ureq(&error).detail())
        })?;
    let announced: Option<u64> = response
        .headers()
        .get("content-length")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse().ok());
    if announced.is_some_and(|length| length != pin.size) {
        return Err(DownloadError::Mismatch);
    }
    receive(
        response.body_mut().as_reader(),
        pin,
        destination,
        cancel,
        progress,
    )
}

/// Downloads `files` in order. `progress` receives the bytes done and the total, and
/// `verify` checks each file once it is in place. On any failure every file is removed.
pub fn fetch_all(
    files: &[(Pin<'_>, PathBuf)],
    cancel: &DownloadCancel,
    progress: &mut dyn FnMut(u64, u64),
    verify: &dyn Fn(&Path) -> Result<(), DownloadError>,
) -> Result<(), DownloadError> {
    let agent = agent(cancel);
    let total = files.iter().map(|(pin, _)| pin.size).sum();
    let mut done = 0;
    let result = files.iter().try_for_each(|(pin, destination)| {
        fetch(&agent, *pin, destination, cancel, &mut |bytes| {
            progress(done + bytes, total);
        })?;
        done += pin.size;
        verify(destination)
    });
    if result.is_err() {
        let _ = remove_files(files.iter().map(|(_, destination)| destination));
    }
    result
}

/// Whether `path` is a regular file of its pinned size.
pub fn is_present(path: &Path, size: u64) -> bool {
    path.symlink_metadata()
        .is_ok_and(|metadata| metadata.is_file() && metadata.len() == size)
}

/// Deletes `paths`; files already gone are fine.
pub fn remove_files(paths: impl IntoIterator<Item = impl AsRef<Path>>) -> io::Result<()> {
    for path in paths {
        match fs::remove_file(path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    Ok(())
}

/// Streams `reader` into a temporary file and keeps it as `destination` only when it
/// has the pinned size and SHA-256.
fn receive(
    mut reader: impl Read,
    pin: Pin<'_>,
    destination: &Path,
    cancel: &DownloadCancel,
    progress: &mut dyn FnMut(u64),
) -> Result<(), DownloadError> {
    let directory = destination
        .parent()
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    let mut partial = tempfile::NamedTempFile::new_in(directory)?;
    let mut hasher = Sha256::new();
    let mut received = 0_u64;
    let mut buffer = vec![0_u8; 64 * 1024];
    loop {
        if cancel.is_cancelled() {
            return Err(DownloadError::Cancelled);
        }
        let count = reader.read(&mut buffer).map_err(|error| {
            if cancel.is_cancelled() {
                DownloadError::Cancelled
            } else {
                DownloadError::Network(
                    crate::services::network_error::NetworkError::from_io(&error).detail(),
                )
            }
        })?;
        if count == 0 {
            break;
        }
        received += count as u64;
        if received > pin.size {
            return Err(DownloadError::Mismatch);
        }
        hasher.update(&buffer[..count]);
        partial.write_all(&buffer[..count])?;
        progress(received);
    }
    if received != pin.size || !matches_sha256(&hasher.finalize(), pin.sha256) {
        return Err(DownloadError::Mismatch);
    }
    partial.as_file().sync_all()?;
    partial
        .persist(destination)
        .map_err(|error| DownloadError::Io(error.error))?;
    Ok(())
}

fn matches_sha256(digest: &[u8], expected: &str) -> bool {
    hex::encode(digest) == expected
}

/// Whether `bytes` match `pin`'s size and SHA-256.
pub fn matches(bytes: &[u8], pin: Pin<'_>) -> bool {
    bytes.len() as u64 == pin.size && matches_sha256(&Sha256::digest(bytes), pin.sha256)
}

/// Whether `text` is a lowercase hexadecimal SHA-256.
pub fn is_sha256(text: &str) -> bool {
    text.len() == 64
        && text
            .chars()
            .all(|character| character.is_ascii_digit() || ('a'..='f').contains(&character))
}

#[cfg(test)]
mod tests;
