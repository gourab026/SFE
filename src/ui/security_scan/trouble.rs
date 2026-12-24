// SPDX-License-Identifier: MIT

//! What can go wrong, in the user's words. The service's own texts are never shown.

use std::time::Duration;

use crate::services::{
    keyring::KeyringError,
    sentrint::{Code, Error, Refusal},
};

pub(super) const SITE: &str = "https://sentrint.com";
const REPOSITORIES: &str = "https://sentrint.com/dashboard/repos";
const ACCOUNT: &str = "https://sentrint.com/dashboard";
pub(super) const BILLING: &str = "https://sentrint.com/dashboard/settings#billing";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Trouble {
    /// The pasted text is no key.
    NotAKey,
    /// The service refuses the key, or the keyring no longer has it.
    KeyStopped,
    KeyringLocked,
    /// The user refused what the keyring asked.
    KeyringDismissed,
    KeyringFailed,
    Unreachable,
    Unreadable,
    Refused(Refusal),
    DidNotFinish,
    /// The setting or the account changed meanwhile, so nobody waits for the answer.
    Outdated,
}

/// What the button beside a trouble does.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Remedy {
    Connect,
    TryAgain,
    NewScan,
    Browse {
        label: &'static str,
        address: &'static str,
    },
}

/// Untranslated texts from the catalogs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Explanation {
    pub(super) title: &'static str,
    pub(super) detail: &'static str,
    pub(super) remedy: Option<Remedy>,
}

impl From<Error> for Trouble {
    fn from(error: Error) -> Self {
        match error {
            Error::Refused(refusal) if refusal.code == Code::InvalidApiKey => Self::KeyStopped,
            Error::Refused(refusal) => Self::Refused(refusal),
            Error::Unreachable(reason) => {
                tracing::debug!(reason = %reason.message(), "the scan service did not answer");
                Self::Unreachable
            }
            Error::Unreadable => Self::Unreadable,
        }
    }
}

impl From<KeyringError> for Trouble {
    fn from(error: KeyringError) -> Self {
        match error {
            KeyringError::Locked => Self::KeyringLocked,
            KeyringError::Dismissed => Self::KeyringDismissed,
            KeyringError::Failed(error) => {
                tracing::warn!(%error, "the keyring did not answer");
                Self::KeyringFailed
            }
        }
    }
}

impl Remedy {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Connect => "Connect again",
            Self::TryAgain => "Try again",
            Self::NewScan => "New scan…",
            Self::Browse { label, .. } => label,
        }
    }
}

const fn explain(title: &'static str, detail: &'static str, remedy: Remedy) -> Explanation {
    Explanation {
        title,
        detail,
        remedy: Some(remedy),
    }
}

const fn open(address: &'static str) -> Remedy {
    Remedy::Browse {
        label: "Open Sentrint",
        address,
    }
}

impl Trouble {
    pub(super) fn explanation(self) -> Explanation {
        match self {
            Self::NotAKey => Explanation {
                title: "This is not a Sentrint key",
                detail: "A key starts with snt_ and has 64 characters.",
                remedy: None,
            },
            Self::KeyStopped => explain(
                "Your key has stopped working",
                "It expired or was removed.",
                Remedy::Connect,
            ),
            Self::KeyringLocked | Self::KeyringDismissed => explain(
                "Your system keyring is locked",
                "Unlock it to use your Sentrint key.",
                Remedy::TryAgain,
            ),
            Self::KeyringFailed => explain(
                "Can’t use the system keyring",
                "SFE keeps your Sentrint key there.",
                Remedy::TryAgain,
            ),
            Self::Unreachable | Self::Outdated => explain(
                "Can’t reach Sentrint",
                "Check your internet connection.",
                Remedy::TryAgain,
            ),
            Self::Unreadable => explain(
                "SFE does not understand Sentrint’s answer",
                "Try again later, or update SFE.",
                Remedy::TryAgain,
            ),
            Self::DidNotFinish => explain(
                "The scan did not finish",
                "Start a new one to try again.",
                Remedy::NewScan,
            ),
            Self::Refused(refusal) => explain_refusal(refusal),
        }
    }

    /// Worth asking again without the user.
    pub(super) fn passes_by_itself(self) -> bool {
        match self {
            Self::Unreachable | Self::Unreadable => true,
            Self::Refused(refusal) => refusal.retry_after.is_some() || refusal.status >= 500,
            _ => false,
        }
    }

    /// How long the service wants to be left alone.
    pub(super) fn pause(self) -> Option<Duration> {
        match self {
            Self::Refused(refusal) => refusal.retry_after,
            _ => None,
        }
    }

    pub(super) fn is_about_key(self) -> bool {
        matches!(
            self,
            Self::KeyStopped | Self::KeyringLocked | Self::KeyringDismissed | Self::KeyringFailed
        )
    }

    /// The service has no result for the scan, and never will.
    pub(super) fn ends_scan(self) -> bool {
        matches!(
            self,
            Self::Refused(Refusal {
                code: Code::ScanNotFound | Code::ReportNotReady,
                ..
            })
        )
    }
}

fn explain_refusal(refusal: Refusal) -> Explanation {
    match refusal.code {
        Code::RepositoryUnavailable => explain_unavailable(refusal),
        Code::InvalidApiKey => Trouble::KeyStopped.explanation(),
        Code::InsufficientScope => explain(
            "This key is not allowed to do that",
            "Create one that may start scans and read their results.",
            Remedy::Connect,
        ),
        Code::TermsRequired => explain(
            "Sentrint has new terms",
            "Accept them in your Sentrint account.",
            open(ACCOUNT),
        ),
        Code::WorkspaceReadOnly | Code::WorkspaceNotFound => explain(
            "Your Sentrint workspace can’t start scans",
            "Check it in your Sentrint account.",
            open(ACCOUNT),
        ),
        Code::WorkspaceConflict => explain(
            "Another scan is still running",
            "Wait for it to end. If there is none, this project belongs to another Sentrint workspace.",
            Remedy::TryAgain,
        ),
        Code::RepositoryTooLarge => Explanation {
            title: "This repository is too large to scan",
            detail: "Sentrint has not used up a scan for it.",
            remedy: None,
        },
        Code::CommitNotOnBranch => explain(
            "This commit is no longer on the branch",
            "Choose another one.",
            Remedy::NewScan,
        ),
        Code::ScanRequiresForce | Code::RulesVersionChanged => explain(
            "This commit was already scanned",
            "Scan it again, or choose another one.",
            Remedy::NewScan,
        ),
        Code::QuotaExhausted => explain(
            "No scans left",
            "Add more in your Sentrint account.",
            Remedy::Browse {
                label: "View plan",
                address: BILLING,
            },
        ),
        Code::ScanSetupBusy | Code::RateLimitExceeded | Code::RateLimitUnavailable => explain(
            "Sentrint is busy",
            "Wait a minute, then try again.",
            Remedy::TryAgain,
        ),
        Code::ScanNotFound | Code::ReportNotReady => Trouble::DidNotFinish.explanation(),
        Code::FindingNotFound | Code::Other => Trouble::Unreadable.explanation(),
    }
}

/// GitHub's status tells the cases apart.
fn explain_unavailable(refusal: Refusal) -> Explanation {
    match refusal.status {
        400 => explain(
            "Sentrint can’t use this branch name",
            "Scan another branch.",
            Remedy::NewScan,
        ),
        422 => explain(
            "This branch is not on GitHub yet",
            "Push it first, then scan.",
            Remedy::NewScan,
        ),
        500.. => explain(
            "Sentrint is busy",
            "Wait a minute, then try again.",
            Remedy::TryAgain,
        ),
        _ => explain(
            "Sentrint can’t open this repository",
            "Allow access in your Sentrint account.",
            open(REPOSITORIES),
        ),
    }
}
