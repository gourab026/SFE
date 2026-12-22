// SPDX-License-Identifier: MIT

//! SFE 0.5 and earlier installed its FileManager1 service under upstream Strata's
//! file name, which a real Strata install also writes. Only a file under that name
//! that starts SFE is treated as SFE's.

use std::path::{Path, PathBuf};

use glib::{KeyFile, KeyFileFlags};

use super::{FILE_MANAGER_SERVICE, read_utf8, remove_if_exists};

const LEGACY_SERVICE: &str = "io.github.lgse.Strata.FileManager1.service";

pub(super) fn is_own(path: &Path) -> bool {
    path.file_name().is_some_and(|name| name == LEGACY_SERVICE) && starts_sfe(path)
}

fn starts_sfe(path: &Path) -> bool {
    let Ok(contents) = read_utf8(path) else {
        return false;
    };
    let config = KeyFile::new();
    if config
        .load_from_data(&contents, KeyFileFlags::NONE)
        .is_err()
    {
        return false;
    }
    let Ok(exec) = config.string("D-BUS Service", "Exec") else {
        return false;
    };
    let Some(program) = exec.split_whitespace().next().map(Path::new) else {
        return false;
    };
    program.file_name().is_some_and(|name| name == "sfe")
        || crate::services::installed_executable().is_ok_and(|current| current == program)
}

pub(super) fn remove_own(service_directory: &Path) -> Result<(), String> {
    let legacy = service_directory.join(LEGACY_SERVICE);
    if is_own(&legacy) {
        remove_if_exists(&legacy)?;
    }
    Ok(())
}

/// The file status reports on: the current name, or SFE's file still under the old name.
pub(super) fn installed_service(service_directory: &Path) -> PathBuf {
    let current = service_directory.join(FILE_MANAGER_SERVICE);
    let legacy = service_directory.join(LEGACY_SERVICE);
    if !current.exists() && is_own(&legacy) {
        legacy
    } else {
        current
    }
}
