// SPDX-License-Identifier: MIT
//! Flatpak and Snap copies of a required program, recognized by their files:
//! asking `flatpak` or `snap` can block on their services.

use std::path::{Path, PathBuf};

use super::Requirement;

#[cfg(test)]
mod tests;

const SYSTEM_FLATPAKS: &str = "/var/lib/flatpak";
const SNAPS: [&str; 2] = ["/snap", "/var/lib/snapd/snap"];
const FLATPAK_ID_LIMIT: usize = 255;
const SNAP_NAME_LIMIT: usize = 40;

pub(super) fn validate(requirement: &Requirement) -> Result<(), String> {
    let Requirement {
        command,
        flatpak,
        snap,
        ..
    } = requirement;
    if command.is_none() && (flatpak.is_some() || snap.is_some()) {
        return Err("flatpak and snap belong to a command requirement".into());
    }
    if flatpak.as_deref().is_some_and(|id| !flatpak_id(id)) {
        return Err("flatpak must be an application id".into());
    }
    if snap.as_deref().is_some_and(|name| !snap_name(name)) {
        return Err("snap must be a snap name".into());
    }
    Ok(())
}

fn flatpak_id(id: &str) -> bool {
    id.len() <= FLATPAK_ID_LIMIT
        && id.split('.').count() >= 3
        && id.split('.').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
        })
}

fn snap_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= SNAP_NAME_LIMIT
        && !name.starts_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Whether a copy is installed and the trusted tool that starts it exists.
pub(super) fn available(requirement: &Requirement) -> bool {
    let tool = |name| crate::trusted_command::resolve_installed(name).is_ok();
    let flatpaks = [
        glib::user_data_dir().join("flatpak"),
        PathBuf::from(SYSTEM_FLATPAKS),
    ];
    requirement
        .flatpak
        .as_deref()
        .is_some_and(|id| flatpak_installed(id, &flatpaks) && tool("flatpak"))
        || requirement
            .snap
            .as_deref()
            .is_some_and(|name| snap_installed(name, &SNAPS) && tool("snap"))
}

fn flatpak_installed(id: &str, roots: &[impl AsRef<Path>]) -> bool {
    roots.iter().any(|root| {
        root.as_ref()
            .join("app")
            .join(id)
            .join("current/active")
            .is_dir()
    })
}

/// The metadata is readable only while the snap is enabled and mounted.
fn snap_installed(name: &str, roots: &[impl AsRef<Path>]) -> bool {
    roots.iter().any(|root| {
        root.as_ref()
            .join(name)
            .join("current/meta/snap.yaml")
            .is_file()
    })
}
