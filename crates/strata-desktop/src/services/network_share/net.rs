// SPDX-License-Identifier: MIT

//! Runs Samba's `net usershare` for this account.

use std::{
    ffi::{OsStr, OsString},
    fs,
    os::unix::{
        ffi::{OsStrExt, OsStringExt},
        fs::MetadataExt,
    },
    path::{Path, PathBuf},
};

use super::{Access, MARK, Share, base_command, command};
use crate::trusted_command;

const NOT_SET_UP: &str = "Set up sharing in Settings first";

/// Whether an administrator has let this account share folders.
pub(super) fn allowed() -> bool {
    setting("usershare max shares").is_some_and(|most| most != "0") && group().is_some()
}

pub(super) fn allows_visitors() -> bool {
    setting("usershare allow guests").as_deref() == Some("Yes")
        && setting("map to guest").is_some_and(|mapped| mapped != "Never")
}

fn setting(name: &str) -> Option<String> {
    let output = super::run(command("testparm").map(|mut command| {
        command.args(["-s", "--parameter-name", name]);
        command
    }))
    .ok()?;
    let value = String::from_utf8(output.stdout).ok()?;
    let value = value.trim();
    (output.status.success() && !value.is_empty()).then(|| value.to_owned())
}

/// The group that may add shares, when this account is in it.
fn group() -> Option<(u32, String)> {
    let folder = setting("usershare path")?;
    let owner = fs::metadata(Path::new(&folder)).ok()?.gid();
    let name = members(&fs::read_to_string("/etc/group").ok()?, owner, &account()?)?;
    Some((owner, name))
}

/// The name of the group `number` if `account` belongs to it in the text of `/etc/group`.
fn members(groups: &str, number: u32, account: &str) -> Option<String> {
    groups.lines().find_map(|line| {
        let mut fields = line.split(':');
        let (name, _, id, members) = (
            fields.next()?,
            fields.next()?,
            fields.next()?,
            fields.next()?,
        );
        let belongs = id.parse() == Ok(number) && members.split(',').any(|one| one == account);
        belongs.then(|| name.to_owned())
    })
}

/// Adds or removes a share.
pub(super) fn usershare(arguments: &[&OsStr]) -> Result<(), String> {
    let net = trusted_command::resolve("net")?;
    let words: Vec<&OsStr> = [net.as_os_str(), "usershare".as_ref()]
        .into_iter()
        .chain(arguments.iter().copied())
        .collect();
    run_in_group(&words).map(|_| ())
}

/// This account's shares. Samba leaves out those whose folder is gone, so its files are read.
pub(super) fn shares() -> Result<Vec<Share>, String> {
    let folder = setting("usershare path").ok_or(NOT_SET_UP)?;
    let account = account().ok_or(NOT_SET_UP)?;
    let find = trusted_command::resolve("find")?;
    let words = [
        find.as_os_str(),
        folder.as_ref(),
        "-maxdepth".as_ref(),
        "1".as_ref(),
        "-type".as_ref(),
        "f".as_ref(),
        "-user".as_ref(),
        account.as_ref(),
        "-exec".as_ref(),
        "cat".as_ref(),
        "{}".as_ref(),
        "+".as_ref(),
    ];
    Ok(parse(&run_in_group(&words)?))
}

/// Runs a command as the group that may share. A session started before the set-up lacks that
/// group, and `sg` takes it on so that nobody has to log in again.
fn run_in_group(words: &[&OsStr]) -> Result<Vec<u8>, String> {
    crate::util::ui_thread::assert_off();
    let (number, name) = group().ok_or(NOT_SET_UP)?;
    let command = if in_group(number) {
        let mut command = base_command(Path::new(words[0]));
        command.args(&words[1..]);
        command
    } else {
        // `sg` runs one line of shell, so every part is quoted.
        let line = words
            .iter()
            .map(|word| quoted(word))
            .collect::<Vec<_>>()
            .join(OsStr::new(" "));
        let mut command =
            command("sg").map_err(|_| "Log out and in again to finish setting up sharing")?;
        command.arg(name).arg("-c").arg(line);
        command
    };
    let output = super::run(Ok(command))?;
    if output.status.success() {
        return Ok(output.stdout);
    }
    tracing::warn!(
        message = %String::from_utf8_lossy(&output.stderr).trim(),
        "Samba refused a change to the shares"
    );
    Err("Samba did not accept the change".to_owned())
}

fn in_group(number: u32) -> bool {
    rustix::process::getegid().as_raw() == number
        || rustix::process::getgroups()
            .is_ok_and(|groups| groups.iter().any(|group| group.as_raw() == number))
}

fn quoted(part: &OsStr) -> OsString {
    let mut quoted = vec![b'\''];
    for byte in part.as_bytes() {
        match byte {
            b'\'' => quoted.extend(b"'\\''"),
            byte => quoted.push(*byte),
        }
    }
    quoted.push(b'\'');
    OsString::from_vec(quoted)
}

/// Reads Samba's share files, one after another.
fn parse(files: &[u8]) -> Vec<Share> {
    let mut shares: Vec<Share> = Vec::new();
    for line in files.split(|byte| *byte == b'\n') {
        if line.starts_with(b"#VERSION ") {
            shares.push(Share {
                name: String::new(),
                folder: PathBuf::new(),
                access: Access::Password,
                can_change: false,
                ours: false,
            });
        } else if let Some(share) = shares.last_mut() {
            read_line(share, line);
        }
    }
    shares.retain(|share| !share.name.is_empty() && share.folder.is_absolute());
    shares.sort_by_key(|share| share.name.to_lowercase());
    shares
}

fn read_line(share: &mut Share, line: &[u8]) {
    let mut parts = line.splitn(2, |byte| *byte == b'=');
    let (Some(key), Some(value)) = (parts.next(), parts.next()) else {
        return;
    };
    match key {
        b"path" => share.folder = PathBuf::from(OsStr::from_bytes(value)),
        b"comment" => share.ours = value == MARK.as_bytes(),
        b"usershare_acl" => {
            share.can_change = value
                .split(|byte| *byte == b',')
                .any(|entry| entry.ends_with(b":F") || entry.ends_with(b":f"));
        }
        b"guest_ok" if value == b"y" => share.access = Access::Anyone,
        b"sharename" => share.name = String::from_utf8_lossy(value).into_owned(),
        _ => {}
    }
}

pub(super) fn account() -> Option<String> {
    glib::user_name().into_string().ok()
}

/// Samba compares share names without case.
pub(super) fn is_account(name: &str) -> bool {
    fs::read_to_string("/etc/passwd").is_ok_and(|accounts| {
        accounts
            .lines()
            .filter_map(|line| line.split(':').next())
            .any(|account| account.eq_ignore_ascii_case(name))
    })
}

#[cfg(test)]
mod tests;
