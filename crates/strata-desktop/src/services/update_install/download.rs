// SPDX-License-Identifier: MIT

use std::io;

pub(super) use crate::services::download_agent::{DownloadTimeouts, download_agent};

use super::InstallCancel;
use crate::services::download_agent::CancelCheck;

impl CancelCheck for InstallCancel {
    fn is_cancelled(&self) -> bool {
        InstallCancel::is_cancelled(self)
    }
}

pub(super) fn describe_download_error(error: &ureq::Error) -> String {
    match error {
        ureq::Error::Timeout(
            ureq::Timeout::Resolve | ureq::Timeout::Connect | ureq::Timeout::SendRequest,
        ) => crate::i18n::tr(
            "Could not reach the download server — check your connection and try again",
        ),
        ureq::Error::Timeout(_) => {
            crate::i18n::tr("The download stalled — check your connection and try again")
        }
        other => rust_i18n::t!(
            "Could not download the update: %{error}",
            error = crate::services::network_error::NetworkError::from_ureq(other).detail()
        )
        .into_owned(),
    }
}

pub(super) fn describe_read_error(error: &io::Error) -> String {
    match error
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<ureq::Error>())
    {
        Some(error) => describe_download_error(error),
        None => rust_i18n::t!(
            "Could not download the update: %{error}",
            error = crate::services::network_error::NetworkError::from_io(error).detail()
        )
        .into_owned(),
    }
}
