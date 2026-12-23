// SPDX-License-Identifier: MIT

//! The update row's status wording for the installed build and a check's result.

use gtk::glib;

use crate::services::{BuildKind, UpdateCheck, Version};

pub(super) fn shows_available_release_notes(result: &UpdateCheck) -> bool {
    matches!(result, UpdateCheck::Available { .. })
}

/// The installed build's identity, for the update row's idle status line:
/// just the version for a stable build, or `Version {version} · {label}`
/// when running a prerelease -- so a user on an RC or nightly always sees
/// what they currently have installed, not just a bare version number.
pub(super) fn installed_version_status(version: &Version, kind: BuildKind) -> String {
    if kind == BuildKind::Stable {
        return rust_i18n::t!("Version %{version}", version = version).into_owned();
    }
    rust_i18n::t!(
        "Version %{version} · %{value1}",
        version = version,
        value1 = kind.localized_label()
    )
    .into_owned()
}

pub(super) fn update_check_message(result: &UpdateCheck) -> String {
    match result {
        UpdateCheck::UpToDate => {
            rust_i18n::t!("Up to date — version %{value1}", value1 = crate::build_info::installed_version())
        }
        UpdateCheck::Available { release, .. } => rust_i18n::t!(
            "Update available: <a href=\"%{value1}\">v%{value2}</a>",
            value1 = glib::markup_escape_text(&release.url),
            value2 = glib::markup_escape_text(&release.version)
        ),
        UpdateCheck::Failed(message) => rust_i18n::t!("Couldn't check for updates: %{value1} · <a href=\"https://github.com/gourab026/SFE/releases/latest\">View releases on GitHub</a>", value1 = glib::markup_escape_text(message)),
    }
    .into_owned()
}
