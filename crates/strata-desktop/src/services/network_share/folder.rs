// SPDX-License-Identifier: MIT

use std::{
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

const OTHERS_LIST: u32 = 0o005;
const OTHERS_CHANGE: u32 = 0o007;
const OTHERS_PASS: u32 = 0o001;

/// Why a folder can't be shared.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    /// Samba shares only folders their owner chose.
    NotYours,
    /// The whole home folder or something above it.
    TooMuch,
    /// Samba keeps one folder per line.
    Name,
    Gone,
}

impl Refusal {
    pub fn message(self) -> &'static str {
        match self {
            Self::NotYours => "Only folders you own can be shared",
            Self::TooMuch => "Your whole home folder can't be shared. Choose a folder inside it.",
            Self::Name => "This folder's name can't be shared. Rename the folder first.",
            Self::Gone => "The folder is no longer there",
        }
    }
}

/// The folder to share, with every link followed.
pub fn check(folder: &Path) -> Result<PathBuf, Refusal> {
    check_for(
        folder,
        &glib::home_dir(),
        rustix::process::getuid().as_raw(),
    )
}

fn check_for(folder: &Path, home: &Path, user: u32) -> Result<PathBuf, Refusal> {
    // A link inside a folder could lead back to all of it.
    let folder = folder.canonicalize().map_err(|_| Refusal::Gone)?;
    let home = home.canonicalize().unwrap_or_else(|_| home.to_owned());
    if home.starts_with(&folder) {
        return Err(Refusal::TooMuch);
    }
    let metadata = fs::metadata(&folder).map_err(|_| Refusal::Gone)?;
    if !metadata.is_dir() {
        return Err(Refusal::Gone);
    }
    if metadata.uid() != user {
        return Err(Refusal::NotYours);
    }
    match folder.to_str() {
        Some(path) if !path.contains(char::is_control) => Ok(folder),
        _ => Err(Refusal::Name),
    }
}

/// What visitors without a password can do in a folder. Samba gives them only what every
/// account on this computer has, and home folders are often private.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reach {
    Nothing,
    Read,
    Change,
}

pub fn reach_of_anyone(folder: &Path) -> Reach {
    folder.canonicalize().map_or(Reach::Nothing, |folder| {
        reach_below(&folder, Path::new("/"))
    })
}

/// Looks at the folders above `folder` up to `top`.
fn reach_below(folder: &Path, top: &Path) -> Reach {
    let allows = |path: &Path, wanted: u32| {
        fs::metadata(path).is_ok_and(|metadata| metadata.mode() & wanted == wanted)
    };
    let open_above = folder
        .ancestors()
        .skip(1)
        .take_while(|above| above.starts_with(top))
        .all(|above| allows(above, OTHERS_PASS));
    match open_above {
        true if allows(folder, OTHERS_CHANGE) => Reach::Change,
        true if allows(folder, OTHERS_LIST) => Reach::Read,
        _ => Reach::Nothing,
    }
}

#[cfg(test)]
mod tests;
