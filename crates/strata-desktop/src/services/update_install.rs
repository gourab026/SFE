// SPDX-License-Identifier: MIT

use std::{
    fs,
    io::{Read, Write},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
        mpsc::{self, Receiver, Sender},
    },
};

use crate::services::network_error::NetworkError;

pub(super) mod deb;
mod download;
mod manifest;

use download::{DownloadTimeouts, describe_download_error, describe_read_error, download_agent};

const MAX_UPDATE_ARCHIVE_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum UpdateInstall {
    Downloading {
        downloaded: u64,
        total: Option<u64>,
    },
    Verifying,
    Installing,
    /// Cancellation is no longer possible.
    Finalizing,
    Installed,
    Cancelled,
    Failed(String),
}

const INSTALL_OPEN: u8 = 0;
const INSTALL_CANCELLED: u8 = 1;
const INSTALL_COMMITTED: u8 = 2;

/// Cancellation and commitment to replacement are mutually exclusive.
#[derive(Clone, Debug, Default)]
pub struct InstallCancel(Arc<AtomicU8>);

impl InstallCancel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns false if replacement is already committed and cannot stop.
    pub fn cancel(&self) -> bool {
        self.settle(INSTALL_CANCELLED)
    }

    /// Returns false if cancellation won the race; the binary must not be replaced.
    pub fn try_commit(&self) -> bool {
        self.settle(INSTALL_COMMITTED)
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire) == INSTALL_CANCELLED
    }

    fn settle(&self, state: u8) -> bool {
        match self
            .0
            .compare_exchange(INSTALL_OPEN, state, Ordering::AcqRel, Ordering::Acquire)
        {
            Ok(_) => true,
            Err(current) => current == state,
        }
    }

    fn check(&self) -> Result<(), InstallStop> {
        if self.is_cancelled() {
            return Err(InstallStop::Cancelled);
        }
        Ok(())
    }
}

#[derive(Debug)]
enum InstallStop {
    Cancelled,
    Failed(String),
}

impl From<String> for InstallStop {
    fn from(message: String) -> Self {
        Self::Failed(message)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InstallRequest {
    pub tag: String,
    pub asset_name: String,
    pub advertised_url: String,
}

/// Downloads, verifies and installs `request`'s package.
pub fn install_update(request: InstallRequest, cancel: InstallCancel) -> Receiver<UpdateInstall> {
    let (sender, receiver) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("strata-update-install".into())
        .spawn(move || {
            let outcome = match perform_install(&request, &cancel, &sender) {
                Ok(()) => UpdateInstall::Installed,
                Err(InstallStop::Cancelled) => UpdateInstall::Cancelled,
                Err(InstallStop::Failed(message)) => UpdateInstall::Failed(message),
            };
            let _sent = sender.send(outcome);
        });
    drop(spawned);
    receiver
}

fn perform_install(
    request: &InstallRequest,
    cancel: &InstallCancel,
    progress: &Sender<UpdateInstall>,
) -> Result<(), InstallStop> {
    if !crate::build_info::updater_enabled() {
        return Err(InstallStop::Failed(crate::i18n::tr(
            "In-app updates are disabled in this build.",
        )));
    }
    deb::install(request, cancel, progress)
}

fn fetch_update_metadata(
    url: &str,
    limit: u64,
    cancel: &InstallCancel,
) -> Result<Vec<u8>, InstallStop> {
    cancel.check()?;
    let response = download_agent(DownloadTimeouts::default(), cancel)
        .get(url)
        .header("User-Agent", "strata-file-manager")
        .call();
    cancel.check()?;
    let mut response = response.map_err(|error| match error {
        ureq::Error::StatusCode(404) => crate::i18n::tr("This release has no signed update manifest. Choose a newer release or download it manually."),
        error => rust_i18n::t!(
            "Could not download signed update metadata: %{error}",
            error = NetworkError::from_ureq(&error).detail()
        )
        .into_owned(),
    })?;
    read_metadata_body(&mut response, limit, cancel)
}

fn read_metadata_body(
    response: &mut ureq::http::Response<ureq::Body>,
    limit: u64,
    cancel: &InstallCancel,
) -> Result<Vec<u8>, InstallStop> {
    cancel.check()?;
    if response
        .headers()
        .get("content-length")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok())
        .is_some_and(|length| length > limit)
    {
        return Err(crate::i18n::tr("The signed update metadata is too large").into());
    }
    let mut reader = response.body_mut().as_reader();
    let mut bytes = Vec::new();
    let mut buffer = [0_u8; 4096];
    loop {
        cancel.check()?;
        let read = reader.read(&mut buffer);
        cancel.check()?;
        let count = read.map_err(|error| describe_read_error(&error))?;
        if count == 0 {
            break;
        }
        if bytes.len() as u64 + count as u64 > limit {
            return Err(crate::i18n::tr("The signed update metadata is too large").into());
        }
        bytes.extend_from_slice(&buffer[..count]);
    }
    Ok(bytes)
}

fn download_to_file_bounded(
    url: &str,
    destination: &Path,
    limit: u64,
    cancel: &InstallCancel,
    progress: &Sender<UpdateInstall>,
) -> Result<(), InstallStop> {
    download_to_file_with(
        url,
        destination,
        limit,
        cancel,
        progress,
        DownloadTimeouts::default(),
    )
}

fn download_to_file_with(
    url: &str,
    destination: &Path,
    limit: u64,
    cancel: &InstallCancel,
    progress: &Sender<UpdateInstall>,
    timeouts: DownloadTimeouts,
) -> Result<(), InstallStop> {
    let response = download_agent(timeouts, cancel)
        .get(url)
        .header("User-Agent", "strata-file-manager")
        .call();
    cancel.check()?;
    let mut response = response.map_err(|error| describe_download_error(&error))?;
    let total: Option<u64> = response
        .headers()
        .get("content-length")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse().ok());
    if total.is_some_and(|total| total > limit) {
        return Err(oversized_update());
    }

    let mut reader = response.body_mut().as_reader();
    let mut file = fs::File::create(destination).map_err(|error| {
        rust_i18n::t!(
            "Could not save the update: %{error}",
            error = crate::services::io_error_detail(&error)
        )
        .into_owned()
    })?;
    let mut downloaded = 0_u64;
    let mut buffer = [0_u8; 64 * 1024];
    let _sent = progress.send(UpdateInstall::Downloading { downloaded, total });
    loop {
        cancel.check()?;
        let count = match reader.read(&mut buffer) {
            Ok(count) => count,
            Err(error) => {
                cancel.check()?;
                return Err(describe_read_error(&error).into());
            }
        };
        if count == 0 {
            break;
        }
        downloaded = downloaded.saturating_add(count as u64);
        if downloaded > limit {
            return Err(oversized_update());
        }
        file.write_all(&buffer[..count]).map_err(|error| {
            rust_i18n::t!(
                "Could not save the update: %{error}",
                error = crate::services::io_error_detail(&error)
            )
            .into_owned()
        })?;
        let _sent = progress.send(UpdateInstall::Downloading { downloaded, total });
    }
    Ok(())
}

fn oversized_update() -> InstallStop {
    InstallStop::Failed(crate::i18n::tr(
        "The update is larger than expected and was not installed",
    ))
}

#[cfg(test)]
mod tests;
