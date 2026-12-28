// SPDX-License-Identifier: MIT

//! Hands files to the programs that send them on: the mail program and Bluetooth.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use strata_fs::child_environment;

use crate::trusted_command;

/// Which ways of sending files this computer has.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Ways {
    pub email: bool,
    pub bluetooth: bool,
}

impl Ways {
    pub fn find() -> Self {
        crate::util::ui_thread::assert_off();
        Self {
            email: gio::AppInfo::default_for_uri_scheme("mailto").is_some(),
            bluetooth: has_adapter(Path::new("/sys/class/bluetooth"))
                && bluetooth_program().is_some(),
        }
    }
}

fn has_adapter(class: &Path) -> bool {
    fs::read_dir(class).is_ok_and(|mut adapters| adapters.next().is_some())
}

/// Both take the files and ask for the device themselves.
fn bluetooth_program() -> Option<PathBuf> {
    ["blueman-sendto", "bluetooth-sendto"]
        .into_iter()
        .find_map(|name| trusted_command::resolve(name).ok())
}

pub fn bluetooth_command(files: &[PathBuf]) -> Result<Command, String> {
    let program =
        bluetooth_program().ok_or("No program for sending files over Bluetooth was found")?;
    Ok(quiet(program, files.iter().map(PathBuf::as_path)))
}

/// Opens a new message with the files attached, where the desktop portal can't.
pub fn email_command(files: &[PathBuf]) -> Result<Command, String> {
    let program = trusted_command::resolve("xdg-email")?;
    let attached = files
        .iter()
        .flat_map(|file| [Path::new("--attach"), file.as_path()]);
    Ok(quiet(program, attached))
}

fn quiet<'a>(program: PathBuf, arguments: impl Iterator<Item = &'a Path>) -> Command {
    let mut command = Command::new(program);
    command.args(arguments);
    child_environment::restore_command(&mut command);
    let mut command = crate::host::detached(command);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

#[cfg(test)]
mod tests;
