// SPDX-License-Identifier: MIT

use std::time::Duration;

use serde::Deserialize;

use crate::services::network_error::NetworkError;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Error {
    Refused(Refusal),
    /// No complete answer came. The service may still have acted on the request.
    Unreachable(NetworkError),
    /// The answer was too long, or not the kind this version understands.
    Unreadable,
}

/// A refusal carries nothing the service wrote: its text could repeat the request.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Refusal {
    pub code: Code,
    /// The HTTP status, which tells some cases of [`Code::RepositoryUnavailable`] apart.
    pub status: u16,
    /// How long to wait before the request may be repeated without asking the user.
    /// `None` when it must not be.
    pub retry_after: Option<Duration>,
}

/// The service's own names for what went wrong.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Code {
    InvalidApiKey,
    InsufficientScope,
    TermsRequired,
    WorkspaceReadOnly,
    WorkspaceNotFound,
    /// The repository belongs to another workspace, or this one is already scanning.
    WorkspaceConflict,
    RepositoryTooLarge,
    /// GitHub refused. With status 422 it has no such branch; with 400 the service does
    /// not take the branch's name.
    RepositoryUnavailable,
    CommitNotOnBranch,
    /// The commit has an earlier result. Only the user may decide to scan it again.
    ScanRequiresForce,
    /// Like [`Self::ScanRequiresForce`], and the result is from older rules.
    RulesVersionChanged,
    QuotaExhausted,
    ScanSetupBusy,
    RateLimitExceeded,
    RateLimitUnavailable,
    ScanNotFound,
    FindingNotFound,
    ReportNotReady,
    #[serde(other)]
    Other,
}

impl Code {
    /// Every other refusal needs the user first. That includes `quota_exhausted`, which
    /// names a waiting time too: a later attempt would use up a scan unasked.
    fn passes_by_itself(self) -> bool {
        matches!(
            self,
            Self::RepositoryUnavailable
                | Self::ScanSetupBusy
                | Self::RateLimitExceeded
                | Self::RateLimitUnavailable
        )
    }
}

impl Refusal {
    pub(super) fn new(status: u16, retry_after: Option<&str>, body: &[u8]) -> Self {
        #[derive(Deserialize)]
        struct Problem {
            code: Code,
        }
        let problem = serde_json::from_slice(body);
        let code = problem.map_or(Code::Other, |problem: Problem| problem.code);
        let seconds = retry_after.and_then(|value| value.trim().parse::<u32>().ok());
        Self {
            code,
            status,
            retry_after: seconds
                .filter(|_| code.passes_by_itself())
                .map(|seconds| Duration::from_secs(seconds.into())),
        }
    }
}
