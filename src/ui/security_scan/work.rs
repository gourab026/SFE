// SPDX-License-Identifier: MIT

//! Questions that take the service more than one request. Everything here blocks.

use crate::services::{
    git::GitHubRepository,
    sentrint::{Client, Error, Finding, Id, Page, Pushed, Report, Scan, ScanRequest, ScanStatus},
};

/// How many pages of each list are read. A page has up to 100 entries.
const WORKSPACE_PAGES: usize = 2;
const SCAN_PAGES: usize = 3;
const FINDING_PAGES: usize = 10;
/// Each asks the service once to see which repositories it holds.
const WORKSPACES_SEARCHED: usize = 10;
/// Each point of the chart costs one request.
pub(super) const EARLIER_SCANS: usize = 7;

pub(super) struct Sent {
    pub(super) workspace: Id,
    pub(super) scan: Id,
    pub(super) scans_left: Option<u32>,
}

pub(super) fn submit(client: &Client, pushed: &Pushed, force: bool) -> Result<Sent, Error> {
    let workspace = workspace_for(client, &pushed.repository)?;
    let earlier = if force {
        scans_of(client, &workspace, &pushed.repository)?
    } else {
        Vec::new()
    };
    let request = ScanRequest {
        repository: &pushed.repository,
        branch: Some(&pushed.branch),
        commit: Some(&pushed.commit),
        force,
    };
    let scan = match client.submit(&workspace, &request) {
        Ok(submitted) => submitted.scan_id,
        // It may have started. Asking again would use up another scan, so look for it.
        Err(Error::Unreachable(reason)) if force => {
            scans_of(client, &workspace, &pushed.repository)?
                .into_iter()
                .find(|scan| {
                    scan.commit_sha == pushed.commit
                        && !earlier.iter().any(|known| known.id == scan.id)
                })
                .map(|scan| scan.id)
                .ok_or(Error::Unreachable(reason))?
        }
        Err(error) => return Err(error),
    };
    let account = client.account().ok();
    Ok(Sent {
        workspace,
        scan,
        scans_left: account.map(|account| account.scans_left()),
    })
}

/// The workspace that has the repository already, or else the account's first.
fn workspace_for(client: &Client, repository: &GitHubRepository) -> Result<Id, Error> {
    let mut workspaces = every(WORKSPACE_PAGES, |cursor| client.workspaces(cursor))?.items;
    if workspaces.len() > 1 {
        for workspace in workspaces.iter().take(WORKSPACES_SEARCHED) {
            let held = client.workspace_repositories(&workspace.id)?;
            if held
                .repositories
                .iter()
                .any(|held| is_same(&held.repo_url, repository))
            {
                return Ok(workspace.id.clone());
            }
        }
    }
    if workspaces.is_empty() {
        return Err(Error::Unreadable);
    }
    Ok(workspaces.swap_remove(0).id)
}

fn is_same(address: &str, repository: &GitHubRepository) -> bool {
    GitHubRepository::from_remote(address).as_ref() == Some(repository)
}

fn scans_of(
    client: &Client,
    workspace: &Id,
    repository: &GitHubRepository,
) -> Result<Vec<Scan>, Error> {
    let mut scans = every(SCAN_PAGES, |cursor| client.scans(workspace, cursor))?.items;
    scans.retain(|scan| is_same(&scan.repo_url, repository));
    Ok(scans)
}

/// What the New scan dialog needs to know of the account.
#[derive(Clone, Debug)]
pub(super) struct Known {
    pub(super) scans_left: u32,
    pub(super) workspace: Id,
    /// The finished scans of the repository, the newest first.
    pub(super) scans: Vec<Scan>,
}

pub(super) fn known(client: &Client, repository: &GitHubRepository) -> Result<Known, Error> {
    let scans_left = client.account()?.scans_left();
    let workspace = workspace_for(client, repository)?;
    let mut scans = scans_of(client, &workspace, repository)?;
    scans.retain(|scan| scan.status == ScanStatus::Done);
    Ok(Known {
        scans_left,
        workspace,
        scans,
    })
}

/// Everything one scan found.
#[derive(Clone, Debug)]
pub(super) struct Found {
    pub(super) report: Report,
    pub(super) findings: Vec<Finding>,
    /// There are more than SFE reads.
    pub(super) cut: bool,
}

pub(super) fn found(client: &Client, scan: &Id) -> Result<Found, Error> {
    let report = client.report(scan)?;
    let findings = every(FINDING_PAGES, |cursor| client.findings(scan, cursor))?;
    Ok(Found {
        report,
        findings: findings.items,
        cut: findings.cut,
    })
}

/// How many problems an earlier scan found, and when it ended.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Point {
    pub(super) time: i64,
    pub(super) problems: u32,
}

/// Scans before `scan` of commits that `is_on_branch` knows, the oldest first. One whose
/// report cannot be read is left out.
pub(super) fn history(
    client: &Client,
    (workspace, repository): (&Id, &GitHubRepository),
    scan: &Id,
    is_on_branch: impl Fn(&str) -> bool,
) -> Result<Vec<Point>, Error> {
    let scans = scans_of(client, workspace, repository)?;
    let shown = scans.iter().position(|found| found.id == *scan);
    let mut commits: Vec<&str> = Vec::new();
    let mut points = Vec::new();
    for earlier in &scans[shown.map_or(0, |shown| shown + 1)..] {
        let wanted = earlier.status == ScanStatus::Done
            && !commits.contains(&earlier.commit_sha.as_str())
            && is_on_branch(&earlier.commit_sha);
        if !wanted {
            continue;
        }
        commits.push(&earlier.commit_sha);
        if let Ok(report) = client.report(&earlier.id) {
            points.push(Point {
                time: earlier.updated_at,
                problems: crate::services::sentrint::Problems::from(&report).total(),
            });
        }
        if commits.len() == EARLIER_SCANS {
            break;
        }
    }
    points.reverse();
    Ok(points)
}

struct Every<T> {
    items: Vec<T>,
    cut: bool,
}

/// Reads a list page by page, up to a limit.
fn every<T>(
    pages: usize,
    read: impl Fn(Option<&str>) -> Result<Page<T>, Error>,
) -> Result<Every<T>, Error> {
    let mut items = Vec::new();
    let mut cursor = None;
    for _ in 0..pages {
        let page = read(cursor.as_deref())?;
        items.extend(page.data);
        cursor = page.next_cursor;
        if cursor.is_none() {
            break;
        }
    }
    Ok(Every {
        items,
        cut: cursor.is_some(),
    })
}

#[cfg(test)]
mod tests;
