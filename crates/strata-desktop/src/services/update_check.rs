// SPDX-License-Identifier: MIT

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use super::update_install::{InstallRequest, deb};
use super::{
    DocumentBlock,
    network_error::NetworkError,
    parse_markdown,
    release_version::{BuildKind, ReleaseSummary, Version, best_update},
};

/// GitHub does not count requests to this endpoint against the API rate limit.
const CONNECTION_TEST_URL: &str = "https://api.github.com/rate_limit";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
/// Minimum interval between automatic checks.
const CHECK_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
impl BuildKind {
    /// The build kind's name in the app language, for display.
    pub fn localized_label(self) -> String {
        crate::i18n::tr(match self {
            BuildKind::Stable => "Stable",
            BuildKind::Nightly => "build_kind.nightly",
            BuildKind::Alpha => "Alpha",
            BuildKind::Beta => "Beta",
            BuildKind::Rc => "Release candidate",
        })
    }
}

/// Everything needed to identify and describe a release: what build it is, its
/// exact tag and display version, where it was published, and its rendered notes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReleaseMetadata {
    /// The full, prerelease-bearing version for display, e.g. `0.5.0-rc.1`.
    pub version: String,
    pub url: String,
    pub notes: String,
    pub note_blocks: Vec<DocumentBlock>,
    pub kind: BuildKind,
    /// The exact tag as published on GitHub, e.g. `v0.5.0-rc.1`.
    pub tag: String,
    pub published_at: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum UpdateCheck {
    UpToDate,
    Available {
        release: ReleaseMetadata,
        install: InstallRequest,
    },
    Failed(String),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ReleaseNotes {
    Found(ReleaseMetadata),
    Unavailable { url: String },
    Failed { message: String, url: String },
}

#[derive(Deserialize)]
struct ReleaseResponse {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<ReleaseAsset>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    published_at: Option<String>,
}

#[derive(Deserialize)]
struct ReleaseAsset {
    name: String,
    browser_download_url: String,
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(REQUEST_TIMEOUT))
        .build()
        .into()
}

fn request_json<T: serde::de::DeserializeOwned>(url: &str) -> Result<T, ureq::Error> {
    agent()
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header("User-Agent", "strata-file-manager")
        .call()
        .and_then(|mut response| response.body_mut().read_json::<T>())
}

/// Reaches the update server the way an update check does, without using its rate limit.
pub fn test_connection() -> Result<(), NetworkError> {
    agent()
        .get(CONNECTION_TEST_URL)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header("User-Agent", "strata-file-manager")
        .call()
        .map(drop)
        .map_err(|error| NetworkError::from_ureq(&error))
}

/// Converts a GitHub API release into [`release_version`](super::release_version)'s pure
/// representation. This is the only place `update_check` interprets
/// `ReleaseResponse`'s wire shape.
///
/// Returns `None` when `tag_name` does not match the tag grammar --
/// [`Version::parse`] is the sole authority on that, so a malformed release
/// is dropped here rather than reaching any eligibility check.
///
/// `download_url` is `None` when no asset matches [`deb::package_name`] for this
/// architecture; `is_eligible` treats that the same as a draft, since an
/// update the user cannot install must never be offered.
fn to_release_summary(release: &ReleaseResponse) -> Option<ReleaseSummary> {
    let version = Version::parse(&release.tag_name)?;
    let archive = deb::package_name(&version.to_string());
    let download_url = release
        .assets
        .iter()
        .find(|asset| asset.name == archive)
        .filter(|_| has_assets(release, &deb::MANIFEST_ASSETS))
        .map(|asset| asset.browser_download_url.clone());
    Some(ReleaseSummary {
        tag: release.tag_name.clone(),
        version,
        draft: release.draft,
        prerelease: release.prerelease,
        download_url,
        published_at: release.published_at.clone(),
        notes: release.body.clone().unwrap_or_default(),
    })
}

/// Renders a [`ReleaseSummary`] into the display-ready shape the settings
/// dialogs consume.
fn release_metadata(release: &ReleaseSummary) -> ReleaseMetadata {
    ReleaseMetadata {
        version: release.version.to_string(),
        url: release_page_url(&release.tag),
        notes: release.notes.clone(),
        note_blocks: parse_markdown(&release.notes).blocks,
        kind: release.version.build_kind(),
        tag: release.tag.clone(),
        published_at: release.published_at.clone(),
    }
}

/// Fetches the newest final release: GitHub's `/releases/latest` never returns a
/// draft or prerelease, and [`best_update`] checks that again.
fn fetch_latest(etag: Option<&str>) -> LatestFetch {
    match request_json_conditional::<ReleaseResponse>(&format!("{}/latest", deb::API_ROOT), etag) {
        Ok(Some((release, etag))) => LatestFetch::Fetched {
            releases: to_release_summary(&release).into_iter().collect(),
            etag,
        },
        Ok(None) => LatestFetch::Unchanged,
        Err(ureq::Error::StatusCode(404)) => LatestFetch::Fetched {
            releases: Vec::new(),
            etag: None,
        },
        Err(error) => LatestFetch::Failed(error),
    }
}

fn cache_dir() -> PathBuf {
    glib::user_cache_dir().join(strata_core::product::DIR_NAME)
}

fn update_check_cache_path() -> PathBuf {
    cache_dir().join("update-check.toml")
}

fn release_notes_cache_path() -> PathBuf {
    cache_dir().join("release-notes.toml")
}

fn read_cache_file<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    toml::from_str(&fs::read_to_string(path).ok()?).ok()
}

fn write_cache_file<T: Serialize>(path: &Path, value: &T) {
    let result = (|| -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let value = toml::to_string_pretty(value).map_err(io::Error::other)?;
        crate::storage::atomic_write(path, value.as_bytes())
    })();
    if let Err(error) = result {
        tracing::warn!(%error, path = %path.display(), "unable to save update-check cache");
    }
}

fn unix_seconds_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0)
}

/// The installed tag's notes, or when GitHub last had no release for it. An entry for
/// a missing release has no `notes`, so older versions that require them refetch.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct CachedReleaseNotes {
    tag: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    notes: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    published_at: Option<String>,
    /// Rechecked after [`CHECK_INTERVAL`], so notes published later still appear.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    unavailable_at: Option<u64>,
}

#[derive(Clone, Serialize, Deserialize)]
struct CachedRelease {
    tag: String,
    draft: bool,
    prerelease: bool,
    download_url: Option<String>,
    published_at: Option<String>,
    notes: String,
}

fn to_cached_release(release: &ReleaseSummary) -> CachedRelease {
    CachedRelease {
        tag: release.tag.clone(),
        draft: release.draft,
        prerelease: release.prerelease,
        download_url: release.download_url.clone(),
        published_at: release.published_at.clone(),
        notes: release.notes.clone(),
    }
}

fn from_cached_release(cached: &CachedRelease) -> Option<ReleaseSummary> {
    Some(ReleaseSummary {
        tag: cached.tag.clone(),
        version: Version::parse(&cached.tag)?,
        draft: cached.draft,
        prerelease: cached.prerelease,
        download_url: cached.download_url.clone(),
        published_at: cached.published_at.clone(),
        notes: cached.notes.clone(),
    })
}

#[derive(Clone, Serialize, Deserialize)]
struct UpdateCheckCache {
    checked_at: u64,
    #[serde(default)]
    etag: Option<String>,
    #[serde(default)]
    releases: Vec<CachedRelease>,
    /// Older versions cached the failure already translated; such a cache is stale.
    #[serde(default, rename = "error", skip_serializing)]
    legacy_error: Option<String>,
    #[serde(default)]
    failure: Option<NetworkError>,
}

fn cache_is_fresh(cache: &UpdateCheckCache, force: bool, now: u64) -> bool {
    !force
        && cache.legacy_error.is_none()
        && now.saturating_sub(cache.checked_at) < CHECK_INTERVAL.as_secs()
}

/// Returns `None` when the server responds with `304 Not Modified`.
fn request_json_conditional<T: serde::de::DeserializeOwned>(
    url: &str,
    etag: Option<&str>,
) -> Result<Option<(T, Option<String>)>, ureq::Error> {
    let mut request = agent()
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header("User-Agent", "strata-file-manager");
    if let Some(etag) = etag {
        request = request.header("If-None-Match", etag);
    }
    let mut response = request.call()?;
    if response.status().as_u16() == 304 {
        return Ok(None);
    }
    let etag = response
        .headers()
        .get("etag")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let body = response.body_mut().read_json::<T>()?;
    Ok(Some((body, etag)))
}

enum LatestFetch {
    Fetched {
        releases: Vec<ReleaseSummary>,
        etag: Option<String>,
    },
    Unchanged,
    Failed(ureq::Error),
}

fn install_request(release: &ReleaseSummary) -> Option<InstallRequest> {
    Some(InstallRequest {
        tag: release.tag.clone(),
        asset_name: deb::package_name(&release.version.to_string()),
        advertised_url: release.download_url.clone()?,
    })
}

fn has_assets(release: &ReleaseResponse, names: &[&str]) -> bool {
    names
        .iter()
        .all(|name| release.assets.iter().any(|asset| asset.name == *name))
}

/// The pure selection step of [`check_for_updates`], split out so it can be
/// exercised against fixtures with no network involved.
fn select_update(installed: &Version, releases: &[ReleaseSummary]) -> UpdateCheck {
    let offer = best_update(installed, releases)
        .and_then(|release| Some((release_metadata(release), install_request(release)?)));
    match offer {
        Some((release, install)) => UpdateCheck::Available { release, install },
        None => UpdateCheck::UpToDate,
    }
}

fn select_cached_update(installed: &Version, cached: &[CachedRelease]) -> UpdateCheck {
    let releases: Vec<_> = cached.iter().filter_map(from_cached_release).collect();
    select_update(installed, &releases)
}

fn check_from_cache(cache: &UpdateCheckCache, installed: &Version) -> UpdateCheck {
    match &cache.failure {
        Some(failure) => UpdateCheck::Failed(request_failure_message(failure)),
        None => select_cached_update(installed, &cache.releases),
    }
}

fn fetch_update(installed: &Version, force: bool) -> UpdateCheck {
    let path = update_check_cache_path();
    let cache = read_cache_file::<UpdateCheckCache>(&path);
    let now = unix_seconds_now();
    if let Some(cache) = cache
        .as_ref()
        .filter(|cache| cache_is_fresh(cache, force, now))
    {
        return check_from_cache(cache, installed);
    }

    // Earlier data is kept for conditional retries, even when this request fails.
    let (etag, releases) = cache
        .map(|cache| (cache.etag, cache.releases))
        .unwrap_or_default();
    let (etag, releases, failure) = match fetch_latest(etag.as_deref()) {
        LatestFetch::Fetched { releases, etag } => {
            (etag, releases.iter().map(to_cached_release).collect(), None)
        }
        LatestFetch::Unchanged => (etag, releases, None),
        LatestFetch::Failed(error) => (etag, releases, Some(NetworkError::from_ureq(&error))),
    };
    let cache = UpdateCheckCache {
        checked_at: now,
        etag,
        releases,
        legacy_error: None,
        failure,
    };
    write_cache_file(&path, &cache);
    check_from_cache(&cache, installed)
}

fn fetch_exact_release(tag: &str) -> ReleaseNotes {
    let path = release_notes_cache_path();
    let now = unix_seconds_now();
    let cached = read_cache_file::<CachedReleaseNotes>(&path)
        .and_then(|cached| cached_release_notes(cached, tag, now));
    if let Some(notes) = cached {
        return notes;
    }
    let response = request_json::<ReleaseResponse>(&format!("{}/tags/{tag}", deb::API_ROOT));
    let (notes, cache) = exact_release_outcome(tag, response, now);
    if let Some(cache) = cache {
        write_cache_file(&path, &cache);
    }
    notes
}

fn cached_release_notes(cached: CachedReleaseNotes, tag: &str, now: u64) -> Option<ReleaseNotes> {
    if cached.tag != tag {
        return None;
    }
    let url = release_page_url(tag);
    if let Some(checked_at) = cached.unavailable_at {
        // A check stamped in the future came from a clock that ran ahead; recheck now.
        let fresh = checked_at <= now && now - checked_at < CHECK_INTERVAL.as_secs();
        return fresh.then_some(ReleaseNotes::Unavailable { url });
    }
    let (notes, version) = cached.notes.zip(Version::parse(tag))?;
    Some(ReleaseNotes::Found(ReleaseMetadata {
        version: version.to_string(),
        url,
        note_blocks: parse_markdown(&notes).blocks,
        notes,
        kind: version.build_kind(),
        tag: tag.to_owned(),
        published_at: cached.published_at,
    }))
}

fn exact_release_outcome(
    tag: &str,
    response: Result<ReleaseResponse, ureq::Error>,
    now: u64,
) -> (ReleaseNotes, Option<CachedReleaseNotes>) {
    let mut cache = CachedReleaseNotes {
        tag: tag.to_owned(),
        notes: None,
        published_at: None,
        unavailable_at: Some(now),
    };
    let url = release_page_url(tag);
    match response.as_ref().map(to_release_summary) {
        Ok(Some(summary)) => {
            cache.notes = Some(summary.notes.clone());
            cache.published_at = summary.published_at.clone();
            cache.unavailable_at = None;
            (ReleaseNotes::Found(release_metadata(&summary)), Some(cache))
        }
        Ok(None) | Err(ureq::Error::StatusCode(404)) => {
            (ReleaseNotes::Unavailable { url }, Some(cache))
        }
        Err(error) => {
            let message = request_error_message(error);
            (ReleaseNotes::Failed { message, url }, None)
        }
    }
}

fn request_error_message(error: &ureq::Error) -> String {
    request_failure_message(&NetworkError::from_ureq(error))
}

fn request_failure_message(failure: &NetworkError) -> String {
    match failure {
        NetworkError::Status { code: 403 | 429 } => {
            crate::i18n::tr("GitHub API rate limit reached")
        }
        NetworkError::Status { code } => {
            rust_i18n::t!("GitHub API returned HTTP %{code}", code = code).into_owned()
        }
        other => {
            rust_i18n::t!("Network request failed: %{error}", error = other.detail()).into_owned()
        }
    }
}

pub fn release_page_url(tag: &str) -> String {
    format!("{}/tag/{tag}", deb::RELEASES_URL)
}

/// Checks GitHub for a newer release off the GTK thread.
/// `force` bypasses the cache interval.
pub fn check_for_updates(installed: Version, force: bool) -> Receiver<UpdateCheck> {
    let (sender, receiver) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("strata-update-check".into())
        .spawn(move || {
            let _sent = sender.send(fetch_update(&installed, force));
        });
    drop(spawned);
    receiver
}

/// Fetches the release whose tag exactly matches `tag`, e.g.
/// [`crate::build_info::RELEASE_TAG`].
pub fn fetch_release_notes(tag: &'static str) -> Receiver<ReleaseNotes> {
    let (sender, receiver) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("strata-release-notes".into())
        .spawn(move || {
            let _sent = sender.send(fetch_exact_release(tag));
        });
    drop(spawned);
    receiver
}

#[cfg(test)]
mod tests;
