// SPDX-License-Identifier: MIT

//! Updates of SFE's own Debian package. The running program downloads and checks the
//! package; `pkexec sfe --install-update` then repeats every check on a copy only root
//! can write, so nothing running as the user can swap what gets installed.

use std::{
    fs::{self, File},
    io::{self, Read},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc::Sender,
};

use serde::Deserialize;

use super::{
    InstallCancel, InstallRequest, InstallStop, UpdateInstall, download_to_file_bounded,
    fetch_update_metadata, manifest,
};
use crate::services::{Version, installed_executable};

pub(in crate::services) const API_ROOT: &str =
    "https://api.github.com/repos/gourab026/SFE/releases";
pub(in crate::services) const COMMITS_ROOT: &str =
    "https://api.github.com/repos/gourab026/SFE/commits";
pub(in crate::services) const RELEASES_URL: &str = "https://github.com/gourab026/SFE/releases";
pub(in crate::services) const MANIFEST_ASSETS: [&str; 2] = [MANIFEST_NAME, SIGNATURES_NAME];
/// The argument `pkexec` starts the installed program with.
pub const INSTALL_ARGUMENT: &str = "--install-update";

const REPOSITORY: &str = "gourab026/SFE";
const MANIFEST_NAME: &str = "sfe-update-manifest.json";
const SIGNATURES_NAME: &str = "sfe-update-manifest.signatures.json";
const PACKAGE_FILE: &str = "update.deb";
const DOMAIN: &[u8] = b"sfe-update-manifest-v1\0";
const TRUSTED_KEYS_JSON: &str = include_str!("../../../../../data/sfe-update-keys.json");
const PACKAGE: &str = "sfe";
const EXECUTABLE: &str = "/usr/bin/sfe";
const SYSTEM_PATH: &str = "/usr/sbin:/usr/bin:/sbin:/bin";
/// `pkexec`'s own exit statuses: the password dialog was dismissed, or access was denied.
const DISMISSED: i32 = 126;
const DENIED: i32 = 127;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: u32,
    repository: String,
    tag: String,
    packages: Vec<manifest::SignedFile>,
}

/// The package's published name, e.g. `sfe_0.3.0_amd64.deb`.
pub(in crate::services) fn package_name(version: &str) -> String {
    let architecture = match std::env::consts::ARCH {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        other => other,
    };
    format!("{PACKAGE}_{version}_{architecture}.deb")
}

fn tag_version(tag: &str) -> Result<Version, String> {
    tag.strip_prefix('v')
        .and_then(Version::parse)
        .filter(|version| tag == format!("v{version}"))
        .ok_or_else(|| crate::i18n::tr("Invalid release tag"))
}

fn package_url(request: &InstallRequest) -> Result<String, String> {
    let version = tag_version(&request.tag)?;
    if request.asset_name != package_name(&version.to_string()) {
        return Err(crate::i18n::tr(
            "The release names an unexpected update artifact.",
        ));
    }
    let expected = format!(
        "{RELEASES_URL}/download/{}/{}",
        request.tag, request.asset_name
    );
    if request.advertised_url != expected {
        return Err(crate::i18n::tr(
            "The release points at an unexpected download location.",
        ));
    }
    Ok(expected)
}

fn trusted_keys() -> Result<Vec<String>, String> {
    serde_json::from_str(TRUSTED_KEYS_JSON).map_err(|error| {
        rust_i18n::t!("Invalid built-in release keys: %{error}", error = error).into_owned()
    })
}

/// The signed description of `tag`'s package for this architecture.
fn authenticate(
    bytes: &[u8],
    signatures: &[u8],
    tag: &str,
    keys: &[String],
) -> Result<manifest::VerifiedRelease, String> {
    manifest::verify_signatures(DOMAIN, bytes, signatures, keys)?;
    let manifest: Manifest = serde_json::from_slice(bytes).map_err(|error| {
        rust_i18n::t!("Invalid signed update manifest: %{error}", error = error).into_owned()
    })?;
    if manifest.schema != 1 || manifest.repository != REPOSITORY || manifest.tag != tag {
        return Err(crate::i18n::tr(
            "The signed manifest does not identify the selected Strata release",
        ));
    }
    let name = package_name(&tag_version(tag)?.to_string());
    manifest
        .packages
        .into_iter()
        .find(|package| package.name == name)
        .ok_or_else(|| {
            crate::i18n::tr("The signed manifest does not contain this architecture's update")
        })
        .and_then(manifest::VerifiedRelease::of_file)
}

pub(super) fn install(
    request: &InstallRequest,
    cancel: &InstallCancel,
    progress: &Sender<UpdateInstall>,
) -> Result<(), InstallStop> {
    ensure_packaged()?;
    let pkexec = crate::trusted_command::resolve("pkexec")
        .map_err(|_| crate::i18n::tr("Updating needs pkexec, which is not installed."))?;
    let url = package_url(request)?;
    let _sent = progress.send(UpdateInstall::Verifying);
    let root = format!("{RELEASES_URL}/download/{}", request.tag);
    let bytes = fetch_update_metadata(
        &format!("{root}/{MANIFEST_NAME}"),
        manifest::MAX_MANIFEST_BYTES,
        cancel,
    )?;
    let signatures = fetch_update_metadata(
        &format!("{root}/{SIGNATURES_NAME}"),
        manifest::MAX_SIGNATURES_BYTES,
        cancel,
    )?;
    let release = authenticate(&bytes, &signatures, &request.tag, &trusted_keys()?)?;

    let directory = download_directory()?;
    let package = directory.path().join(PACKAGE_FILE);
    download_to_file_bounded(&url, &package, release.archive_size(), cancel, progress)?;
    let _sent = progress.send(UpdateInstall::Verifying);
    release.verify_archive(&package, cancel)?;
    for (name, contents) in [(MANIFEST_NAME, &bytes), (SIGNATURES_NAME, &signatures)] {
        fs::write(directory.path().join(name), contents)
            .map_err(|error| crate::services::io_error_message(&error))?;
    }

    let _sent = progress.send(UpdateInstall::Installing);
    if !cancel.try_commit() {
        return Err(InstallStop::Cancelled);
    }
    let _sent = progress.send(UpdateInstall::Finalizing);
    let output = Command::new(pkexec)
        .args([EXECUTABLE, INSTALL_ARGUMENT, &request.tag])
        .arg(directory.path())
        .stdin(Stdio::null())
        .output()
        .map_err(|error| crate::services::io_error_message(&error))?;
    privileged_result(output.status.code(), &output.stderr)
}

fn privileged_result(code: Option<i32>, stderr: &[u8]) -> Result<(), InstallStop> {
    match code {
        Some(0) => Ok(()),
        Some(DISMISSED) => Err(InstallStop::Cancelled),
        Some(DENIED) => Err(crate::i18n::tr(
            "Installing the update needs an administrator's permission.",
        )
        .into()),
        _ => Err(failure_reason(stderr).into()),
    }
}

/// apt's last `E:` line, else the last line of any kind.
fn failure_reason(output: &[u8]) -> String {
    let output = String::from_utf8_lossy(output);
    let mut lines = output.lines().rev().map(str::trim);
    lines
        .clone()
        .find(|line| line.starts_with("E: "))
        .or_else(|| lines.find(|line| !line.is_empty()))
        .map_or_else(
            || crate::i18n::tr("The package manager could not install the update."),
            str::to_owned,
        )
}

fn download_directory() -> Result<tempfile::TempDir, String> {
    let cache = glib::user_cache_dir().join(strata_core::product::DIR_NAME);
    fs::create_dir_all(&cache)
        .and_then(|()| {
            tempfile::Builder::new()
                .prefix("update-")
                .tempdir_in(&cache)
        })
        .map_err(|error| {
            rust_i18n::t!(
                "Could not stage the update: %{error}",
                error = crate::services::io_error_detail(&error)
            )
            .into_owned()
        })
}

/// Only the copy dpkg installed may be replaced through dpkg.
fn ensure_packaged() -> Result<(), String> {
    let owned = installed_executable().is_ok_and(|path| path == Path::new(EXECUTABLE))
        && crate::trusted_command::command("dpkg-query").is_ok_and(|mut query| {
            query
                .args(["--search", "--", EXECUTABLE])
                .env("LC_ALL", "C")
                .output()
                .is_ok_and(|output| owned_by_package(&output.stdout))
        });
    if owned {
        return Ok(());
    }
    Err(crate::i18n::tr(
        "This copy was not installed from the .deb package, so it cannot update itself. Download the new version from GitHub.",
    ))
}

fn owned_by_package(output: &[u8]) -> bool {
    String::from_utf8_lossy(output)
        .lines()
        .filter_map(|line| line.split_once(": "))
        .any(|(packages, path)| {
            path == EXECUTABLE
                && packages
                    .split(", ")
                    .any(|package| package.split(':').next() == Some(PACKAGE))
        })
}

/// Runs as root with paths an unprivileged caller chose. Nothing in `directory` is
/// trusted: its files are copied first and only the copies are checked and installed.
pub fn install_as_root(tag: &str, directory: &Path) -> Result<(), String> {
    if !crate::build_info::updater_enabled() {
        return Err(crate::i18n::tr(
            "In-app updates are disabled in this build.",
        ));
    }
    if !rustix::process::geteuid().is_root() {
        return Err(crate::i18n::tr(
            "Installing the update needs an administrator's permission.",
        ));
    }
    let staging = tempfile::Builder::new()
        .prefix("sfe-update-")
        // apt reads the package as its own unprivileged user.
        .permissions(fs::Permissions::from_mode(0o755))
        .tempdir_in("/var/tmp")
        .map_err(|error| crate::services::io_error_message(&error))?;
    let package = stage_verified(
        tag,
        directory,
        staging.path(),
        &trusted_keys()?,
        &crate::build_info::installed_version(),
    )?;
    let output = apt_install(&package)?
        .output()
        .map_err(|error| crate::services::io_error_message(&error))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(failure_reason(&output.stderr))
    }
}

fn stage_verified(
    tag: &str,
    source: &Path,
    staging: &Path,
    keys: &[String],
    installed: &Version,
) -> Result<PathBuf, String> {
    let version = tag_version(tag)?;
    if version <= *installed {
        return Err(crate::i18n::tr("This version is already installed."));
    }
    let bytes = read_bounded(&source.join(MANIFEST_NAME), manifest::MAX_MANIFEST_BYTES)?;
    let signatures = read_bounded(
        &source.join(SIGNATURES_NAME),
        manifest::MAX_SIGNATURES_BYTES,
    )?;
    let release = authenticate(&bytes, &signatures, tag, keys)?;
    let package = staging.join(package_name(&version.to_string()));
    File::create_new(&package)
        .and_then(|mut copy| {
            let source = open_regular(&source.join(PACKAGE_FILE))?;
            // One byte more than signed is enough for the check below to refuse it.
            io::copy(&mut source.take(release.archive_size() + 1), &mut copy)?;
            copy.set_permissions(fs::Permissions::from_mode(0o644))
        })
        .map_err(|error| crate::services::io_error_message(&error))?;
    match release.verify_archive(&package, &InstallCancel::new()) {
        Ok(()) => Ok(package),
        Err(InstallStop::Failed(error)) => Err(error),
        Err(InstallStop::Cancelled) => Err(crate::i18n::tr("Update cancelled")),
    }
}

fn read_bounded(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let mut contents = Vec::new();
    open_regular(path)
        .and_then(|file| file.take(limit + 1).read_to_end(&mut contents))
        .map_err(|error| crate::services::io_error_message(&error))?;
    if contents.len() as u64 > limit {
        return Err(crate::i18n::tr("The signed update metadata is too large"));
    }
    Ok(contents)
}

/// Refuses links, and never waits on a pipe or device.
fn open_regular(path: &Path) -> io::Result<File> {
    use rustix::fs::{Mode, OFlags};
    let file = File::from(rustix::fs::open(
        path,
        OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
        Mode::empty(),
    )?);
    if !file.metadata()?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(file)
}

fn apt_install(package: &Path) -> Result<Command, String> {
    let mut command = crate::trusted_command::command("apt-get")?;
    command
        .args(["--yes", "--no-remove", "-o", "DPkg::Lock::Timeout=60"])
        .arg("install")
        .arg(package)
        .current_dir("/")
        .env_clear()
        .env("PATH", SYSTEM_PATH)
        .env("LC_ALL", "C.UTF-8")
        .env("DEBIAN_FRONTEND", "noninteractive")
        .stdin(Stdio::null())
        .stdout(Stdio::null());
    Ok(command)
}

#[cfg(test)]
mod tests;
