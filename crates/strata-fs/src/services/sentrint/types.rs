// SPDX-License-Identifier: MIT

//! The parts of the service's answers that SFE uses. Text in them comes from outside.

use serde::{Deserialize, Deserializer, Serialize, de::Error as _};

use crate::services::git::GitHubRepository;

/// An identifier made by the service. Checked, because it becomes part of an address.
#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(try_from = "String")]
pub struct Id(String);

impl Id {
    pub fn parse(text: &str) -> Option<Self> {
        let is_uuid = text.len() == 36
            && text.bytes().enumerate().all(|(index, byte)| match index {
                8 | 13 | 18 | 23 => byte == b'-',
                _ => byte.is_ascii_hexdigit(),
            });
        is_uuid.then(|| Self(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Id {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::parse(&text).ok_or("not an identifier")
    }
}

/// One page of a list. `next_cursor` asks for the page after it.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct Page<T> {
    pub data: Vec<T>,
    pub next_cursor: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct Account {
    included_scans_remaining: u32,
    scan_credits: u32,
}

impl Account {
    pub fn scans_left(&self) -> u32 {
        self.included_scans_remaining
            .saturating_add(self.scan_credits)
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct Workspace {
    pub id: Id,
    pub name: String,
}

/// The repositories a workspace holds, the first hundred of them.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct WorkspaceRepositories {
    pub repositories: Vec<TrackedRepository>,
    #[serde(rename = "repositories_truncated")]
    pub truncated: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct TrackedRepository {
    pub repo_url: String,
}

#[derive(Clone, Copy, Debug)]
pub struct ScanRequest<'a> {
    pub repository: &'a GitHubRepository,
    /// `None` scans the repository's default branch.
    pub branch: Option<&'a str>,
    /// `None` scans the newest commit of the branch.
    pub commit: Option<&'a str>,
    /// Scans a commit again that has a result, which uses up another scan. Only when the
    /// user asked for exactly that.
    pub force: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct Submitted {
    pub scan_id: Id,
    pub status: ScanStatus,
    /// The commit already had a scan, so none was used up.
    pub reused: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ScanStatus {
    Pending,
    Running,
    #[serde(alias = "completed")]
    Done,
    Failed,
    Cancelled,
    Archived,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct Scan {
    pub id: Id,
    pub status: ScanStatus,
    pub repo_url: String,
    pub commit_sha: String,
    /// From 0 to 100, once the scan is done.
    pub score: Option<u32>,
    /// In seconds since 1970, like `updated_at`.
    #[serde(deserialize_with = "seconds")]
    pub created_at: i64,
    #[serde(deserialize_with = "seconds")]
    pub updated_at: i64,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
pub enum Grade {
    A,
    B,
    C,
    D,
    F,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct Report {
    pub score: u32,
    pub grade: Grade,
    pub critical: u32,
    pub high: u32,
    pub medium: u32,
    pub low: u32,
    /// The account's plan does not include how to fix the problems.
    pub guidance_locked: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq)]
#[serde(rename_all = "UPPERCASE")]
pub enum Severity {
    Critical,
    High,
    Medium,
    Low,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    Code,
    Dependency,
    Secret,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum FindingStatus {
    Open,
    InProgress,
    Fixed,
    Ignored,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct Finding {
    pub id: Id,
    pub rule_id: String,
    /// Unchecked: it can be absolute or lead out of the repository.
    pub file_path: String,
    pub line: Option<u32>,
    pub severity: Severity,
    pub category: Category,
    pub message: String,
    pub status: FindingStatus,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
pub struct FindingDetail {
    #[serde(flatten)]
    pub finding: Finding,
    /// How to fix it. `None` as well when the guidance is locked.
    pub suggestion: Option<String>,
    pub guidance_locked: bool,
}

fn seconds<'de, D: Deserializer<'de>>(deserializer: D) -> Result<i64, D::Error> {
    let text = String::deserialize(deserializer)?;
    glib::DateTime::from_iso8601(&text, Some(&glib::TimeZone::utc()))
        .map(|time| time.to_unix())
        .map_err(|_| D::Error::custom("not a time"))
}
