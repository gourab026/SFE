// SPDX-License-Identifier: MIT

//! A client for Sentrint's developer API, which scans GitHub repositories for security
//! problems. Every call blocks, sends one request and never repeats it.

mod error;
mod saved;
mod types;

pub use error::{Code, Error, Refusal};
pub use saved::{
    FinishedScan, Problems, ProjectScans, Pushed, Saved, SavedAccount, ScannedCommit, load, save,
};
pub use types::{
    Account, Category, Finding, FindingDetail, FindingStatus, Grade, Id, Page, Report, Scan,
    ScanRequest, ScanStatus, Severity, Submitted, TrackedRepository, Workspace,
    WorkspaceRepositories,
};

use std::{fmt, io::Read, time::Duration};

use serde::de::DeserializeOwned;
use tracing::subscriber::NoSubscriber;
use ureq::{
    Body,
    http::{HeaderValue, Response, header},
};

use super::network_error::NetworkError;

const API: &str = "https://sentrint.com/api/v1";
const TIME_LIMIT: Duration = Duration::from_secs(20);
/// The service asks GitHub several questions before it answers.
const SUBMIT_TIME_LIMIT: Duration = Duration::from_secs(120);
const MAX_ANSWER: u64 = 8 * 1024 * 1024;
const PAGE_SIZE: &str = "100";

/// A key that has the right form. It has no `Display`, and `Debug` does not show it.
#[derive(Clone, Eq, PartialEq)]
pub struct ApiKey(String);

impl ApiKey {
    /// Takes a pasted key: `snt_`, 16 characters, `_` and 43 characters.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let is_key = text.len() == 64
            && text.starts_with("snt_")
            && text.as_bytes()[20] == b'_'
            && text
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'));
        is_key.then(|| Self(text.to_owned()))
    }

    /// For the keyring only.
    pub fn secret(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ApiKey")
    }
}

#[derive(Clone)]
pub struct Client {
    agent: ureq::Agent,
    address: String,
    authorization: HeaderValue,
}

impl Client {
    pub fn new(key: &ApiKey) -> Self {
        Self::with(key, API, ureq::Agent::config_builder().https_only(true))
    }

    /// Talks to a fake server on this computer instead.
    #[cfg(any(test, feature = "test-support"))]
    pub fn for_test(key: &ApiKey, address: &str) -> Self {
        assert!(address.starts_with("http://127.0.0.1:"), "{address}");
        Self::with(key, address, ureq::Agent::config_builder().proxy(None))
    }

    fn with(
        key: &ApiKey,
        address: &str,
        config: ureq::config::ConfigBuilder<ureq::typestate::AgentScope>,
    ) -> Self {
        // A redirect could take the key to another server.
        let config = config
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(TIME_LIMIT))
            .user_agent(strata_core::product::DISPLAY_NAME);
        let mut authorization = HeaderValue::try_from(format!("Bearer {}", key.0))
            .expect("a checked key is a valid header");
        authorization.set_sensitive(true);
        Self {
            agent: config.build().into(),
            address: address.to_owned(),
            authorization,
        }
    }

    pub fn account(&self) -> Result<Account, Error> {
        self.get("/account", &[])
    }

    pub fn workspaces(&self, cursor: Option<&str>) -> Result<Page<Workspace>, Error> {
        self.page("/workspaces", &[], cursor)
    }

    pub fn workspace_repositories(&self, workspace: &Id) -> Result<WorkspaceRepositories, Error> {
        self.get(&format!("/workspaces/{}", workspace.as_str()), &[])
    }

    /// Starts a scan, or finds the one the commit already has.
    ///
    /// After [`Error::Unreachable`] the scan may have started. Repeating the request is
    /// safe only without `force`: it then finds that scan and uses up no other.
    pub fn submit(&self, workspace: &Id, request: &ScanRequest<'_>) -> Result<Submitted, Error> {
        let address = format!("{}/workspaces/{}/scans", self.address, workspace.as_str());
        let body = serde_json::json!({
            "repo_url": request.repository.address(),
            "branch": request.branch,
            "commit_sha": request.commit,
            "force": request.force,
        });
        unlogged(|| {
            let answer = self
                .agent
                .post(address)
                .header(header::AUTHORIZATION, &self.authorization)
                .config()
                .timeout_global(Some(SUBMIT_TIME_LIMIT))
                .build()
                .send_json(body);
            read(answer)
        })
    }

    /// The scans of a workspace, the newest first and of all its repositories.
    pub fn scans(&self, workspace: &Id, cursor: Option<&str>) -> Result<Page<Scan>, Error> {
        let path = format!("/workspaces/{}/scans", workspace.as_str());
        self.page(&path, &[], cursor)
    }

    pub fn scan(&self, scan: &Id) -> Result<Scan, Error> {
        self.get(&format!("/scans/{}", scan.as_str()), &[])
    }

    pub fn report(&self, scan: &Id) -> Result<Report, Error> {
        self.get(&format!("/scans/{}/report", scan.as_str()), &[])
    }

    pub fn findings(&self, scan: &Id, cursor: Option<&str>) -> Result<Page<Finding>, Error> {
        self.page("/findings", &[("scan_id", scan.as_str())], cursor)
    }

    pub fn finding(&self, finding: &Id) -> Result<FindingDetail, Error> {
        self.get(&format!("/findings/{}", finding.as_str()), &[])
    }

    fn page<T: DeserializeOwned>(
        &self,
        path: &str,
        filter: &[(&str, &str)],
        cursor: Option<&str>,
    ) -> Result<Page<T>, Error> {
        let mut query = filter.to_vec();
        query.push(("limit", PAGE_SIZE));
        query.extend(cursor.map(|cursor| ("cursor", cursor)));
        self.get(path, &query)
    }

    fn get<T: DeserializeOwned>(&self, path: &str, query: &[(&str, &str)]) -> Result<T, Error> {
        unlogged(|| {
            let answer = self
                .agent
                .get(format!("{}{path}", self.address))
                .header(header::AUTHORIZATION, &self.authorization)
                .query_pairs(query.iter().copied())
                .call();
            read(answer)
        })
    }
}

/// With `RUST_LOG=trace` the HTTP library logs the bytes it sends, the key among them.
fn unlogged<T>(request: impl FnOnce() -> T) -> T {
    tracing::subscriber::with_default(NoSubscriber::default(), request)
}

fn read<T: DeserializeOwned>(answer: Result<Response<Body>, ureq::Error>) -> Result<T, Error> {
    let mut answer = answer.map_err(|error| Error::Unreachable(NetworkError::from_ureq(&error)))?;
    let mut body = Vec::new();
    // ureq's own limit counts the bytes before they are unpacked.
    let complete = answer
        .body_mut()
        .as_reader()
        .take(MAX_ANSWER + 1)
        .read_to_end(&mut body);
    if answer.status().is_success() {
        complete.map_err(|error| Error::Unreachable(NetworkError::from_io(&error)))?;
        if body.len() as u64 > MAX_ANSWER {
            return Err(Error::Unreadable);
        }
        return serde_json::from_slice(&body).map_err(|_| Error::Unreadable);
    }
    let retry_after = answer.headers().get(header::RETRY_AFTER);
    Err(Error::Refused(Refusal::new(
        answer.status().as_u16(),
        retry_after.and_then(|value| value.to_str().ok()),
        &body,
    )))
}

#[cfg(test)]
mod tests;
