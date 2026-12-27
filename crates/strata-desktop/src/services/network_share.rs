// SPDX-License-Identifier: MIT

//! Shares folders on the network with Samba. An administrator allows it once; after that
//! `net usershare` adds and removes shares for this account alone.

mod folder;
mod net;

use std::{
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

use strata_fs::child_environment;

use crate::trusted_command;

pub use folder::{Reach, Refusal, check, reach_of_anyone};

const SET_UP: &str = include_str!("network_share/set-up.sh");
/// The packages' copy, which has an administrator prompt that says what it is for.
const PACKAGED_SET_UP: &str = "/usr/lib/sfe/share-set-up";
/// The comment SFE gives its shares, so it never stops those of other programs.
const MARK: &str = "SFE";
/// Holds the account whose share password was set: Samba keeps its own list from users.
const PASSWORD_SET: &str = "network-share-account";
/// Samba's own limit for a share's name.
const LONGEST_NAME: usize = 80;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Access {
    /// This account's share password.
    Password,
    Anyone,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Share {
    pub name: String,
    pub folder: PathBuf,
    pub access: Access,
    pub can_change: bool,
    /// Made by SFE, not by another program.
    pub ours: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Readiness {
    NoSamba,
    /// An administrator has not allowed sharing yet, or no share password was set.
    NotSetUp,
    Stopped,
    Ready,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SetUpError {
    /// The administrator prompt was closed.
    Dismissed,
    NoSamba,
    WrongAccount,
    Settings,
    Password,
    Service,
}

impl SetUpError {
    fn from_exit(code: Option<i32>) -> Self {
        match code {
            // pkexec's own: the prompt was dismissed, or the answer was wrong.
            Some(126 | 127) => Self::Dismissed,
            Some(10) => Self::NoSamba,
            Some(11) => Self::WrongAccount,
            Some(13) => Self::Password,
            Some(14) => Self::Service,
            _ => Self::Settings,
        }
    }

    pub fn message(self) -> &'static str {
        match self {
            Self::Dismissed => "Sharing needs an administrator's permission once",
            Self::NoSamba => "Samba is not installed",
            Self::WrongAccount => "This account can't share folders",
            Self::Settings => "Samba's settings could not be changed",
            Self::Password => "Samba did not accept the password",
            Self::Service => "Samba could not be started",
        }
    }
}

/// What the set-up found that people should know.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SetUp {
    /// Samba was in use before and shares whole home folders too.
    pub shares_homes: bool,
}

pub fn readiness() -> Readiness {
    crate::util::ui_thread::assert_off();
    if ["smbd", "net", "testparm"]
        .iter()
        .any(|tool| trusted_command::resolve(tool).is_err())
    {
        return Readiness::NoSamba;
    }
    if !net::allowed() || !password_was_set() {
        return Readiness::NotSetUp;
    }
    if service_runs() {
        Readiness::Ready
    } else {
        Readiness::Stopped
    }
}

fn password_was_set() -> bool {
    let set_for = std::fs::read_to_string(password_mark()).ok();
    set_for.is_some() && set_for == net::account()
}

fn password_mark() -> PathBuf {
    crate::storage::state_directory().join(PASSWORD_SET)
}

fn service_runs() -> bool {
    ["smbd.service", "smb.service"].iter().any(|unit| {
        run(command("systemctl").map(|mut command| {
            command.args(["is-active", "--quiet", unit]);
            command
        }))
        .is_ok_and(|output| output.status.success())
    })
}

/// Asks for an administrator, then readies Samba and sets this account's share password.
/// Setting it again changes the password.
pub fn set_up(password: &str) -> Result<SetUp, SetUpError> {
    crate::util::ui_thread::assert_off();
    if !is_usable_password(password) {
        return Err(SetUpError::Password);
    }
    let mut command = command("pkexec").map_err(|_| SetUpError::Settings)?;
    let packaged =
        std::fs::read_to_string(PACKAGED_SET_UP).is_ok_and(|packaged| packaged == SET_UP);
    if packaged {
        command.arg(PACKAGED_SET_UP);
    } else {
        // `sh` reads the script from its argument, so the password alone is on the input.
        command.args(["/bin/sh", "-c", SET_UP, "sfe-share-set-up"]);
    }
    command.stdin(Stdio::piped()).stdout(Stdio::piped());
    let mut child = command.spawn().map_err(|_| SetUpError::Settings)?;
    if let Some(mut input) = child.stdin.take() {
        // A dismissed prompt closes the pipe; the exit code tells it.
        let _ = input.write_all(format!("{password}\n").as_bytes());
    }
    let output = child.wait_with_output().map_err(|_| SetUpError::Settings)?;
    if !output.status.success() {
        return Err(SetUpError::from_exit(output.status.code()));
    }
    if let Some(account) = net::account() {
        crate::storage::atomic_write(&password_mark(), account.as_bytes())
            .map_err(|_| SetUpError::Settings)?;
    }
    Ok(SetUp {
        shares_homes: output.stdout.starts_with(b"homes"),
    })
}

/// The password travels as one line.
pub fn is_usable_password(password: &str) -> bool {
    !password.is_empty() && !password.contains(['\n', '\r', '\0'])
}

/// The folders this account shares.
pub fn shares() -> Result<Vec<Share>, String> {
    net::shares()
}

pub fn add(share: &Share) -> Result<(), String> {
    if !is_valid_name(&share.name) {
        return Err("This name can't be used for a shared folder".to_owned());
    }
    // Samba follows links, so it gets the folder that was checked.
    let folder = check(&share.folder).map_err(|refusal| refusal.message().to_owned())?;
    let account = net::account().ok_or("This account can't share folders")?;
    let who = match share.access {
        Access::Password => account.as_str(),
        Access::Anyone => "Everyone",
    };
    let access = format!("{who}:{}", if share.can_change { "F" } else { "R" });
    let guests = match share.access {
        Access::Password => "guest_ok=n",
        Access::Anyone => "guest_ok=y",
    };
    net::usershare(&[
        "add".as_ref(),
        share.name.as_ref(),
        folder.as_os_str(),
        MARK.as_ref(),
        access.as_ref(),
        guests.as_ref(),
    ])
}

/// Puts `new` in the place of `old`, which stays shared if that fails.
pub fn replace(old: &Share, new: &Share) -> Result<(), String> {
    add(new)?;
    if old.name.eq_ignore_ascii_case(&new.name) {
        return Ok(());
    }
    remove(&old.name)
}

pub fn remove(name: &str) -> Result<(), String> {
    net::usershare(&["delete".as_ref(), name.as_ref()])
}

/// Stops the shares SFE made. Where sharing was never allowed there are none.
pub fn remove_ours() -> Result<(), String> {
    crate::util::ui_thread::assert_off();
    if trusted_command::resolve("net").is_err() || !net::allowed() {
        return Ok(());
    }
    shares()?
        .iter()
        .filter(|share| share.ours)
        .try_for_each(|share| remove(&share.name))
}

/// Whether Samba lets visitors in without a password.
pub fn allows_visitors() -> bool {
    crate::util::ui_thread::assert_off();
    net::allows_visitors()
}

/// The name people sign in with.
pub fn account() -> Option<String> {
    net::account()
}

/// Whether Samba takes `name` for a share. An account's name opens its home folder instead.
pub fn is_valid_name(name: &str) -> bool {
    is_well_formed(name) && !net::is_account(name)
}

/// [`is_valid_name`] without looking up the accounts, for checks while typing.
pub fn is_well_formed(name: &str) -> bool {
    let reserved = ["global", "homes", "printers", "ipc$", "print$", "admin$"];
    !name.trim().is_empty()
        && name.trim() == name
        && name.chars().count() <= LONGEST_NAME
        && !name.starts_with('-')
        && !name.chars().any(is_refused)
        && !reserved.contains(&name.to_lowercase().as_str())
}

fn is_refused(letter: char) -> bool {
    letter.is_control() || "%<>*?|/\\+=;:\",[]".contains(letter)
}

/// A name for `folder` that is valid and not in `taken`.
pub fn suggested_name(folder: &Path, taken: &[Share]) -> String {
    let own: String = folder
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
        .chars()
        .filter(|letter| !is_refused(*letter))
        .take(LONGEST_NAME - 4)
        .collect();
    let own = own.trim_matches([' ', '-']);
    let base = if is_valid_name(own) { own } else { "Shared" };
    let free = |name: &str| {
        !taken
            .iter()
            .any(|share| share.name.eq_ignore_ascii_case(name))
    };
    (1..)
        .map(|number| match number {
            1 => base.to_owned(),
            _ => format!("{base} {number}"),
        })
        .find(|name| free(name))
        .unwrap_or_else(|| base.to_owned())
}

/// The command that lets Samba through a firewall that is on, for the user to run.
pub fn firewall_command() -> Option<&'static str> {
    let ufw = std::fs::read_to_string("/etc/ufw/ufw.conf")
        .is_ok_and(|settings| settings.lines().any(|line| line.trim() == "ENABLED=yes"));
    if ufw {
        return Some("sudo ufw allow samba");
    }
    Path::new("/run/firewalld").exists().then_some(
        "sudo firewall-cmd --permanent --add-service=samba && sudo firewall-cmd --reload",
    )
}

fn command(name: &str) -> Result<Command, String> {
    Ok(base_command(&trusted_command::resolve(name)?))
}

fn base_command(program: &Path) -> Command {
    let mut command = Command::new(program);
    child_environment::restore_command(&mut command);
    command
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .stderr(Stdio::piped());
    command
}

fn run(command: Result<Command, String>) -> Result<Output, String> {
    command?
        .output()
        .map_err(|error| crate::error_text::io_error_message(&error))
}

#[cfg(test)]
mod tests;
