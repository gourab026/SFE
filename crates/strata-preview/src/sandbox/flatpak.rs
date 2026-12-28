// SPDX-License-Identifier: MIT

//! No box can be opened inside another one, so a Flatpak lets the computer's own
//! bubblewrap open it. The renderer still runs with the programs of the Flatpak's runtime.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    process::Command,
};

use crate::host::{self, Flatpak};

#[cfg(test)]
mod tests;

const BINDS: [&str; 4] = ["--ro-bind", "--ro-bind-try", "--bind", "--dev-bind-try"];

/// Set streams and the process group after this, as with [`host::attached`].
pub(super) fn boxed(command: Command) -> Command {
    match host::flatpak() {
        Some(flatpak) => host::attached(on_computer(&command, flatpak, flatpak.library_folders())),
        None => command,
    }
}

/// The same box with every bound path as the computer knows it, and the libraries that
/// Flatpak adds to the runtime.
fn on_computer(
    command: &Command,
    flatpak: &Flatpak,
    libraries: Vec<(PathBuf, PathBuf)>,
) -> Command {
    let mut outside = Command::new(command.get_program());
    let mut arguments = command.get_args();
    while let Some(argument) = arguments.next() {
        if argument == "--" {
            add_libraries(&mut outside, libraries);
            outside.arg("--").args(arguments);
            break;
        }
        outside.arg(argument);
        if BINDS.iter().any(|bind| argument == *bind)
            && let Some(source) = arguments.next()
        {
            outside.arg(flatpak.on_host(Path::new(source)));
        }
    }
    outside
}

fn add_libraries(command: &mut Command, folders: Vec<(PathBuf, PathBuf)>) {
    let mut search = OsString::new();
    for (outside, inside) in folders {
        if !search.is_empty() {
            search.push(":");
        }
        // Codecs keep theirs one folder deeper.
        search.push(&inside);
        search.push(":");
        search.push(inside.join("lib"));
        command.arg("--ro-bind-try").arg(outside).arg(inside);
    }
    command.args(["--setenv", "LD_LIBRARY_PATH"]).arg(search);
    command.args(["--ro-bind-try", "/usr/share/fonts", "/run/host/fonts"]);
}
