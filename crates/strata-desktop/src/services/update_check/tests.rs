// SPDX-License-Identifier: MIT

use std::{
    io::{Read, Write},
    net::TcpListener,
};

use super::{
    BuildKind, CHECK_INTERVAL, CachedReleaseNotes, DocumentBlock, NetworkError, ReleaseNotes,
    ReleaseResponse, ReleaseSummary, UpdateCheck, UpdateCheckCache, Version, cache_is_fresh,
    cached_release_notes, check_from_cache, deb, exact_release_outcome, from_cached_release,
    release_metadata, release_page_url, request_error_message, request_json_conditional,
    select_update, to_cached_release, to_release_summary,
};

fn version(tag: &str) -> Version {
    Version::parse(tag).unwrap_or_else(|| panic!("expected {tag} to parse"))
}

fn release_response(json: &str) -> ReleaseResponse {
    serde_json::from_str(json).expect("release fixture should deserialize")
}

/// A GitHub asset JSON object for the package this platform would download.
fn matching_asset_json(version: &str) -> String {
    let name = deb::package_name(version);
    format!(r#"{{"name":"{name}","browser_download_url":"https://example.invalid/{name}"}}"#)
}

#[test]
fn a_newer_sfe_release_is_offered_only_with_its_package_and_signed_manifest() {
    const PACKAGE: &str = "sfe_0.4.0_amd64.deb";
    const MANIFEST: &str = "sfe-update-manifest.json";
    const SIGNATURES: &str = "sfe-update-manifest.signatures.json";
    let root = "https://github.com/gourab026/SFE/releases/download/v0.4.0";
    let check = |installed: &str, assets: &[&str]| {
        let assets: Vec<_> = assets
            .iter()
            .map(|name| format!(r#"{{"name":"{name}","browser_download_url":"{root}/{name}"}}"#))
            .collect();
        let response = release_response(&format!(
            r#"{{"tag_name":"v0.4.0","assets":[{}]}}"#,
            assets.join(",")
        ));
        let releases: Vec<_> = to_release_summary(&response).into_iter().collect();
        select_update(&version(installed), &releases)
    };
    let all = [PACKAGE, MANIFEST, SIGNATURES];

    let UpdateCheck::Available { release, install } = check("0.3.0", &all) else {
        panic!("a newer signed release is offered");
    };
    assert_eq!(
        release.url,
        "https://github.com/gourab026/SFE/releases/tag/v0.4.0"
    );
    assert_eq!(
        (install.tag.as_str(), install.asset_name.as_str()),
        ("v0.4.0", PACKAGE)
    );
    assert_eq!(install.advertised_url, format!("{root}/{PACKAGE}"));

    assert_eq!(check("0.4.0", &all), UpdateCheck::UpToDate);
    for missing in all {
        let assets: Vec<_> = all.into_iter().filter(|name| *name != missing).collect();
        assert_eq!(check("0.3.0", &assets), UpdateCheck::UpToDate, "{missing}");
    }
}

// --- ReleaseResponse -> ReleaseSummary conversion ------------------------

#[test]
fn malformed_tag_is_dropped() {
    let response = release_response(
        r#"{"tag_name":"not-a-version","draft":false,"prerelease":false,"assets":[]}"#,
    );
    assert!(to_release_summary(&response).is_none());
}

#[test]
fn non_matching_arch_asset_yields_no_download_url() {
    let response = release_response(
        r#"{"tag_name":"v0.5.0","draft":false,"prerelease":false,
        "assets":[{"name":"sfe_0.5.0_bogus.deb","browser_download_url":"https://example.invalid/x"}]}"#,
    );
    let summary = to_release_summary(&response).expect("tag should parse");
    assert!(summary.download_url.is_none());
}

#[test]
fn release_metadata_tolerates_missing_publication_fields() {
    let asset = matching_asset_json("0.5.0");
    let response = release_response(&format!(
        r#"{{"tag_name":"v0.5.0","draft":false,"prerelease":false,"assets":[{asset}]}}"#
    ));
    let summary = to_release_summary(&response).expect("tag should parse");
    assert!(summary.published_at.is_none());
}

#[test]
fn release_metadata_identifies_the_build() {
    let asset = matching_asset_json("0.5.0-rc.1");
    let response = release_response(&format!(
        r#"{{"tag_name":"v0.5.0-rc.1","draft":false,"prerelease":true,
        "published_at":"2026-08-01T00:00:00Z","assets":[{asset}]}}"#
    ));
    let summary = to_release_summary(&response).expect("tag should parse");
    let metadata = release_metadata(&summary);
    assert_eq!(metadata.version, "0.5.0-rc.1");
    assert_eq!(metadata.tag, "v0.5.0-rc.1");
    assert_eq!(metadata.kind, BuildKind::Rc);
    assert_eq!(
        metadata.published_at.as_deref(),
        Some("2026-08-01T00:00:00Z")
    );
    assert_eq!(
        metadata.url,
        "https://github.com/gourab026/SFE/releases/tag/v0.5.0-rc.1"
    );
}

// --- release notes plumbing, unchanged --------------------------------

#[test]
fn release_body_is_retained() {
    let asset = matching_asset_json("1.2.3");
    let response = release_response(&format!(
        r###"{{"tag_name":"v1.2.3","draft":false,"prerelease":false,"assets":[{asset}],"body":"<!-- Release notes generated using configuration in .github/release.yml at v1.2.3 -->\n\n## Changes\n\n- Fast"}}"###
    ));
    let summary = to_release_summary(&response).expect("tag should parse");
    let release = release_metadata(&summary);
    assert_eq!(release.version, "1.2.3");
    assert_eq!(
        release.notes,
        "<!-- Release notes generated using configuration in .github/release.yml at v1.2.3 -->\n\n## Changes\n\n- Fast"
    );
    assert!(
        matches!(
            release.note_blocks.first(),
            Some(DocumentBlock::Heading { .. })
        ),
        "{:?}",
        release.note_blocks
    );
    assert!(!format!("{:?}", release.note_blocks).contains("&lt;!--"));
}

#[test]
fn missing_or_null_release_body_becomes_empty_notes() {
    for json in [
        r#"{"tag_name":"v1.2.3","draft":false,"prerelease":false,"assets":[]}"#,
        r#"{"tag_name":"v1.2.3","draft":false,"prerelease":false,"assets":[],"body":null}"#,
    ] {
        let summary = to_release_summary(&release_response(json)).expect("tag should parse");
        assert!(release_metadata(&summary).notes.is_empty());
    }
}

/// What the next window reads back from `release-notes.toml`.
fn reread(cache: Option<CachedReleaseNotes>) -> CachedReleaseNotes {
    let text = toml::to_string_pretty(&cache.expect("the outcome should be cached"))
        .expect("the cache entry should serialize");
    toml::from_str(&text).expect("the cache entry should read back")
}

#[test]
fn a_tag_without_a_release_is_cached_as_unavailable_until_the_recheck_interval() {
    let tag = "v1.2.0-rc.1";
    let unavailable = ReleaseNotes::Unavailable {
        url: release_page_url(tag),
    };
    let unparsable = r#"{"tag_name":"not-a-version","draft":false,"prerelease":false,"assets":[]}"#;
    for response in [
        Err(ureq::Error::StatusCode(404)),
        Ok(release_response(unparsable)),
    ] {
        let (notes, cache) = exact_release_outcome(tag, response, 1_000);
        assert_eq!(notes, unavailable);
        let cache = reread(cache);
        let recheck_at = 1_000 + CHECK_INTERVAL.as_secs();
        assert_eq!(
            cached_release_notes(cache.clone(), tag, recheck_at - 1),
            Some(unavailable.clone())
        );
        assert_eq!(cached_release_notes(cache.clone(), tag, recheck_at), None);
        assert_eq!(cached_release_notes(cache.clone(), tag, 999), None);
        assert_eq!(cached_release_notes(cache, "v1.2.0", 1_000), None);
    }
}

#[test]
fn found_release_notes_stay_cached_in_the_format_earlier_versions_wrote() {
    let tag = "v1.2.3";
    let response = release_response(
        r###"{"tag_name":"v1.2.3","draft":false,"prerelease":false,"assets":[],"body":"## Changes","published_at":"2026-01-01T00:00:00Z"}"###,
    );
    let (notes, cache) = exact_release_outcome(tag, Ok(response), 1_000);
    let earlier: CachedReleaseNotes = toml::from_str(
        "tag = \"v1.2.3\"\nnotes = \"## Changes\"\npublished_at = \"2026-01-01T00:00:00Z\"\n",
    )
    .expect("an earlier cache file should read");
    assert_eq!(reread(cache), earlier);
    let much_later = 1_000 + 10 * CHECK_INTERVAL.as_secs();
    assert_eq!(cached_release_notes(earlier, tag, much_later), Some(notes));
}

#[test]
fn a_failed_release_notes_request_is_not_cached() {
    let (notes, cache) = exact_release_outcome("v1.2.3", Err(ureq::Error::StatusCode(500)), 1_000);
    assert!(matches!(notes, ReleaseNotes::Failed { .. }), "{notes:?}");
    assert_eq!(cache, None);
}

#[test]
fn rate_limit_failures_have_a_distinct_message() {
    assert_eq!(
        request_error_message(&ureq::Error::StatusCode(429)),
        "GitHub API rate limit reached"
    );
}

#[test]
fn other_api_failures_include_the_status() {
    assert_eq!(
        request_error_message(&ureq::Error::StatusCode(500)),
        "GitHub API returned HTTP 500"
    );
}

#[test]
fn release_page_url_uses_the_exact_published_tag() {
    assert_eq!(
        release_page_url("v1.2.3"),
        "https://github.com/gourab026/SFE/releases/tag/v1.2.3"
    );
}

fn cache(checked_at: u64) -> UpdateCheckCache {
    UpdateCheckCache {
        checked_at,
        etag: None,
        releases: Vec::new(),
        legacy_error: None,
        failure: None,
    }
}

#[test]
fn a_check_just_under_the_interval_is_fresh() {
    let cache = cache(1_000);
    let now = 1_000 + CHECK_INTERVAL.as_secs() - 1;
    assert!(cache_is_fresh(&cache, false, now));
}

#[test]
fn a_check_at_or_past_the_interval_is_not_fresh() {
    let cache = cache(1_000);
    let now = 1_000 + CHECK_INTERVAL.as_secs();
    assert!(!cache_is_fresh(&cache, false, now));
}

#[test]
fn a_forced_check_is_never_fresh() {
    let cache = cache(1_000);
    assert!(!cache_is_fresh(&cache, true, 1_000));
}

#[test]
fn a_cache_from_the_future_is_still_fresh() {
    // Clock rollback must not make the cache stale through underflow.
    let cache = cache(2_000);
    assert!(cache_is_fresh(&cache, false, 1_000));
}

fn release_summary(tag: &str) -> ReleaseSummary {
    ReleaseSummary {
        tag: tag.to_owned(),
        version: version(tag),
        draft: false,
        prerelease: false,
        download_url: Some("https://example.invalid/asset".to_owned()),
        published_at: Some("2026-01-01T00:00:00Z".to_owned()),
        notes: "Notes".to_owned(),
    }
}

#[test]
fn a_cached_release_round_trips_every_field() {
    let original = release_summary("v0.8.0");
    let restored = from_cached_release(&to_cached_release(&original))
        .expect("a freshly cached release should still parse");
    assert_eq!(restored.tag, original.tag);
    assert_eq!(restored.version, original.version);
    assert_eq!(restored.draft, original.draft);
    assert_eq!(restored.prerelease, original.prerelease);
    assert_eq!(restored.download_url, original.download_url);
    assert_eq!(restored.published_at, original.published_at);
    assert_eq!(restored.notes, original.notes);
}

#[test]
fn a_cached_release_with_an_unparsable_tag_is_dropped() {
    let mut cached = to_cached_release(&release_summary("v0.8.0"));
    cached.tag = "not-a-version".to_owned();
    assert!(from_cached_release(&cached).is_none());
}

#[test]
fn a_cached_failure_remains_a_failure() {
    let mut cache = cache(1_000);
    cache.failure = Some(NetworkError::from_ureq(&ureq::Error::Io(
        std::io::Error::from_raw_os_error(libc::ECONNREFUSED),
    )));
    let restored: UpdateCheckCache =
        toml::from_str(&toml::to_string_pretty(&cache).expect("cache should serialize"))
            .expect("cache should deserialize");

    assert!(cache_is_fresh(&restored, false, 1_000));
    assert_eq!(
        check_from_cache(&restored, &version("v0.8.0")),
        UpdateCheck::Failed("Network request failed: The connection was refused".to_owned())
    );
}

#[test]
fn a_failure_cached_as_translated_text_is_stale() {
    let cache: UpdateCheckCache = toml::from_str(
        "channel = \"stable\"\nchecked_at = 1000\nerror = \"ошибка сетевого запроса\"\n",
    )
    .expect("an older cache should still parse");

    assert!(!cache_is_fresh(&cache, false, 1_000));
}

#[test]
fn a_not_modified_response_reuses_the_cached_representation() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("test server should bind");
    let address = listener
        .local_addr()
        .expect("test server should have an address");
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("test server should accept");
        let mut request = [0_u8; 1024];
        let _read = stream
            .read(&mut request)
            .expect("request should be readable");
        stream
            .write_all(
                b"HTTP/1.1 304 Not Modified\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )
            .expect("response should be writable");
    });

    let result = request_json_conditional::<serde_json::Value>(
        &format!("http://{address}"),
        Some("\"cached-etag\""),
    )
    .expect("304 should not be treated as an error");

    assert!(result.is_none());
    server.join().expect("test server should stop");
}
