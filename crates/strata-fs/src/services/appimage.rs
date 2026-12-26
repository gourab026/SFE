// SPDX-License-Identifier: MIT

//! Apps that come as one AppImage file: what is inside, how to start it on this system, and
//! giving it a place in the app menu.

use std::{
    ffi::OsString,
    io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use crate::sandbox::{
    Cancellation, MediaPreviewBackend, ParseOperation, appimage_launcher::AppImageLauncher, parse,
};

mod header;
mod install;
mod launcher;

use header::{Header, System};
pub use install::{Installed, Places};
pub use launcher::Details;

const ICON_EDGE: i32 = 256;
/// Makes an AppImage unpack itself for each start instead of needing FUSE.
const UNPACK_VARIABLE: &str = "APPIMAGE_EXTRACT_AND_RUN";
/// AppImageLauncher steps in when an AppImage starts and would ask to install it once more.
const NO_LAUNCHER_VARIABLE: &str = "APPIMAGELAUNCHER_DISABLE";
const LAUNCHER_HOOK: &str = "/proc/sys/fs/binfmt_misc/appimage-type2";

/// Why an AppImage cannot run on this computer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Obstacle {
    /// It was made for this other type of processor.
    Processor(&'static str),
    /// It is too old to work without the system's libfuse2.
    Libfuse2,
}

#[derive(Debug)]
pub enum Failure {
    /// The drive the file is on does not let programs run.
    ProgramsForbidden,
    Io(io::Error),
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// An AppImage that is not in the app menu yet.
#[derive(Clone, Debug)]
pub struct Found {
    pub path: PathBuf,
    pub details: Details,
    pub obstacle: Option<Obstacle>,
    pub size: u64,
    /// Set to 1 for each start.
    variables: Vec<&'static str>,
}

pub fn has_extension(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("appimage"))
}

/// Whether the file at `path` is an AppImage. Blocks.
pub fn is_appimage(path: &Path) -> bool {
    read_header(path).is_some()
}

fn read_header(path: &Path) -> Option<Header> {
    Header::read(path).filter(|header| header.marked || has_extension(path))
}

/// Reads the app at `path`; `None` when it is not an AppImage. Blocks.
pub fn inspect(path: &Path) -> Option<Found> {
    let header = read_header(path)?;
    let mounts = header.mounts_itself(&System::current());
    let mut variables = Vec::new();
    if !mounts {
        variables.push(UNPACK_VARIABLE);
    }
    if Path::new(LAUNCHER_HOOK).exists() {
        variables.push(NO_LAUNCHER_VARIABLE);
    }
    Some(Found {
        path: path.to_path_buf(),
        details: read_details(path),
        obstacle: obstacle(&header, mounts),
        size: path.metadata().map_or(0, |metadata| metadata.len()),
        variables,
    })
}

fn obstacle(header: &Header, mounts: bool) -> Option<Obstacle> {
    if let Some(processor) = header.foreign_processor(std::env::consts::ARCH) {
        return Some(Obstacle::Processor(processor));
    }
    (!mounts && !header.unpacks).then_some(Obstacle::Libfuse2)
}

/// What the app says about itself. Without a sandbox or `unsquashfs` only its file name.
fn read_details(path: &Path) -> Details {
    let read = |operation, value| {
        parse(
            path,
            operation,
            value,
            MediaPreviewBackend::Software,
            &Cancellation::default(),
        )
        .map(|output| output.data)
        .inspect_err(|error| tracing::debug!(%error, "unable to read inside the AppImage"))
        .ok()
    };
    let launcher = read(ParseOperation::AppImageLauncher, 0)
        .and_then(|data| AppImageLauncher::from_json(&data).ok());
    let icon = read(ParseOperation::ThumbnailAppImage, ICON_EDGE);
    Details::new(path, launcher.as_ref(), icon)
}

impl Found {
    pub fn needs_terminal(&self) -> bool {
        self.details.needs_terminal()
    }

    /// Makes the file executable. Blocks.
    pub fn prepare(&self) -> Result<(), Failure> {
        install::make_executable(&self.path)
    }

    /// The words that start the app where it is, for a terminal to run.
    pub fn words(&self) -> Vec<OsString> {
        let mut words = vec![OsString::from("env")];
        words.extend(
            self.variables
                .iter()
                .map(|name| OsString::from(format!("{name}=1"))),
        );
        words.push(self.path.clone().into_os_string());
        words.extend(self.details.plain_arguments().map(OsString::from));
        words
    }

    /// Starts the app where it is.
    pub fn command(&self) -> Command {
        let mut command = Command::new(&self.path);
        command
            .args(self.details.plain_arguments())
            .envs(self.variables.iter().map(|name| (*name, "1")))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Some(folder) = self.path.parent() {
            command.current_dir(folder);
        }
        crate::child_environment::restore_command(&mut command);
        command
    }
}
