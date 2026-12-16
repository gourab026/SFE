// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn package_metadata_is_available_to_the_about_page() {
    assert_eq!(REPOSITORY, "https://github.com/gourab026/SFE");
    assert_eq!(AUTHOR, "Gourab Dasgupta:LGSE Ltd.");
}

/// The default `RELEASE_TAG` injected by `build.rs` (no `STRATA_RELEASE_TAG`
/// override, i.e. every developer build and this test run) must be a
/// well-formed tag the release-channel grammar accepts.
#[test]
fn default_release_tag_parses_to_a_version() {
    assert!(
        crate::services::Version::parse(RELEASE_TAG).is_some(),
        "expected {RELEASE_TAG:?} to parse as a Version"
    );
}

/// A developer build has no `STRATA_BUILD_KIND` override, so it must
/// report itself as `Stable` -- the fallback that keeps a build unable to
/// identify itself from silently claiming to be a preview.
#[test]
fn developer_build_reports_stable_build_kind() {
    assert_eq!(build_kind(), BuildKind::Stable);
}

/// For a default build, `installed_version()` parses `RELEASE_TAG`
/// (`v{CARGO_PKG_VERSION}`), which must agree with `VERSION`
/// (`CARGO_PKG_VERSION` itself) once rendered back out.
#[test]
fn installed_version_agrees_with_version_for_a_default_build() {
    assert_eq!(installed_version().to_string(), VERSION);
}

#[test]
fn sfe_updates_itself_only_when_the_build_asks_for_it() {
    let asked = matches!(option_env!("STRATA_UPDATER"), Some("deb" | "enabled"));
    assert_eq!(updater_enabled(), asked);
}

#[test]
fn sfe_builds_without_runtime_integrations_by_default() {
    assert!(
        !runtime_integrations_enabled(),
        "SFE must not install Strata-named portal, D-Bus or udiskie files unless STRATA_INTEGRATIONS=runtime"
    );
}
