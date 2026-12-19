// SPDX-License-Identifier: MIT
//! How to install what an integration still needs.

use super::{PackageManager, Requirement, RequirementResult};

#[cfg(test)]
mod tests;

/// Installing from a ref file also works before Flathub is set up as a remote.
const FLATHUB_REFS: &str = "https://dl.flathub.org/repo/appstream";
const WEBSITE_LIMIT: usize = 200;

/// The package tools on this computer that can install a requirement.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Installers {
    pub manager: Option<PackageManager>,
    pub flatpak: bool,
    pub snap: bool,
}

impl Installers {
    pub fn detect() -> Self {
        let tool = |name| crate::trusted_command::resolve_installed(name).is_ok();
        Self {
            manager: PackageManager::detect(),
            flatpak: tool("flatpak"),
            snap: tool("snap"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Setup {
    /// Plain words separated by spaces; the terminal runs them without a shell.
    Command(String),
    Website(String),
}

impl Requirement {
    /// The distribution's own package first, then Flatpak, then Snap.
    pub fn install_command(&self, installers: Installers) -> Option<String> {
        let package = || {
            let manager = installers.manager?;
            manager.install_command(&[self.packages.get(manager.id())?])
        };
        let flatpak = || {
            let id = self.flatpak.as_ref().filter(|_| installers.flatpak)?;
            Some(format!("flatpak install {FLATHUB_REFS}/{id}.flatpakref"))
        };
        let snap = || {
            let name = self.snap.as_ref().filter(|_| installers.snap)?;
            Some(format!("sudo snap install {name}"))
        };
        package().or_else(flatpak).or_else(snap)
    }
}

/// One step towards a working integration: every missing distribution package
/// together, else the first other command, else a page to download from.
pub fn missing_setup(results: &[RequirementResult], installers: Installers) -> Option<Setup> {
    let missing: Vec<&Requirement> = results
        .iter()
        .filter(|result| !result.satisfied)
        .map(|result| &result.requirement)
        .collect();
    let packages = || {
        let manager = installers.manager?;
        let packages: Vec<&str> = missing
            .iter()
            .filter_map(|requirement| requirement.packages.get(manager.id()))
            .map(String::as_str)
            .collect();
        manager.install_command(&packages)
    };
    let command = || {
        missing
            .iter()
            .find_map(|requirement| requirement.install_command(installers))
    };
    let website = || {
        missing
            .iter()
            .find_map(|requirement| requirement.website.clone())
    };
    packages()
        .or_else(command)
        .map(Setup::Command)
        .or_else(|| website().map(Setup::Website))
}

pub(super) fn validate(requirement: &Requirement) -> Result<(), String> {
    let valid = |url: &str| {
        url.len() <= WEBSITE_LIMIT
            && url
                .strip_prefix("https://")
                .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_alphanumeric()))
            && url.bytes().all(|b| b.is_ascii_graphic())
    };
    if requirement
        .website
        .as_deref()
        .is_some_and(|url| !valid(url))
    {
        return Err("website must be an https address".into());
    }
    Ok(())
}
