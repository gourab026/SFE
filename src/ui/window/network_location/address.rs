// SPDX-License-Identifier: MIT

//! Turns the Connect to server form's plain fields into a GIO address, so
//! nobody has to know that a NAS share is `smb://nas/share`.

use std::net::Ipv6Addr;

use gtk::glib;

/// At most this many hosts from `~/.ssh/config` are offered.
pub(super) const MAX_SSH_HOSTS: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ServerKind {
    Windows,
    Ssh,
    Ftp,
    WebDav,
    Nfs,
}

impl ServerKind {
    pub(super) const ALL: [Self; 5] =
        [Self::Windows, Self::Ssh, Self::Ftp, Self::WebDav, Self::Nfs];

    /// Untranslated; pass through `i18n::tr`.
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Windows => "Windows or NAS share (SMB)",
            Self::Ssh => "SSH server (SFTP)",
            Self::Ftp => "FTP server",
            Self::WebDav => "WebDAV or Nextcloud",
            Self::Nfs => "NFS share",
        }
    }

    /// FTP and WebDAV can also run unencrypted; the others decide for themselves.
    pub(super) fn offers_encryption(self) -> bool {
        matches!(self, Self::Ftp | Self::WebDav)
    }

    pub(super) fn has_port(self) -> bool {
        matches!(self, Self::Ssh | Self::Ftp | Self::WebDav)
    }

    fn scheme(self, encrypted: bool) -> &'static str {
        match (self, encrypted) {
            (Self::Windows, _) => "smb",
            (Self::Ssh, _) => "sftp",
            (Self::Ftp, true) => "ftps",
            (Self::Ftp, false) => "ftp",
            (Self::WebDav, true) => "davs",
            (Self::WebDav, false) => "dav",
            (Self::Nfs, _) => "nfs",
        }
    }

    pub(super) fn default_port(self, encrypted: bool) -> Option<u16> {
        match (self, encrypted) {
            (Self::Ssh, _) => Some(22),
            (Self::Ftp, _) => Some(21),
            (Self::WebDav, true) => Some(443),
            (Self::WebDav, false) => Some(80),
            _ => None,
        }
    }
}

/// The form's fields as typed.
pub(super) struct ServerForm<'a> {
    pub(super) kind: ServerKind,
    pub(super) encrypted: bool,
    pub(super) server: &'a str,
    pub(super) port: &'a str,
    pub(super) folder: &'a str,
    pub(super) user: &'a str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AddressError {
    NoServer,
    BadServer,
    BadPort,
    NoFolder,
}

impl AddressError {
    /// Untranslated; pass through `i18n::tr`.
    pub(super) fn message(self) -> &'static str {
        match self {
            Self::NoServer => "Enter the server's name or IP address.",
            Self::BadServer => "A server name has only letters, numbers, dots and dashes.",
            Self::BadPort => "The port is a number from 1 to 65535.",
            Self::NoFolder => "Enter the shared folder, such as /srv/share.",
        }
    }
}

/// The address to open. A full address or folder path pasted into the Server
/// field is used as it is, and `\\server\share` becomes an SMB address.
pub(super) fn build(form: &ServerForm) -> Result<String, AddressError> {
    let server = form.server.trim();
    if server.contains("://") || server.starts_with(['/', '~']) {
        return Ok(server.to_owned());
    }
    if let Some(path) = server.strip_prefix("\\\\") {
        return windows_path(path);
    }
    let (typed_user, rest) = match server.rsplit_once('@') {
        Some((user, rest)) => (Some(user), rest),
        None => (None, server),
    };
    let (host, typed_port) = split_port(rest);
    let host = host_part(host)?;
    let encrypted = form.encrypted || !form.kind.offers_encryption();
    let port = port_part(
        either(form.port.trim(), typed_port),
        form.kind.default_port(encrypted),
    )?;
    let folder = folder_part(form.folder);
    if form.kind == ServerKind::Nfs && folder.is_empty() {
        return Err(AddressError::NoFolder);
    }
    let user = user_part(form.kind, either(form.user.trim(), typed_user));
    Ok(format!(
        "{}://{user}{host}{port}/{folder}",
        form.kind.scheme(encrypted)
    ))
}

/// A field's value, or else the same value typed into the Server field.
fn either<'a>(field: &'a str, typed: Option<&'a str>) -> Option<&'a str> {
    Some(field)
        .filter(|value| !value.is_empty())
        .or(typed.filter(|value| !value.is_empty()))
}

/// `host:port`, but never splits a bare IPv6 address.
fn split_port(server: &str) -> (&str, Option<&str>) {
    if let Some(inner) = server.strip_prefix('[')
        && let Some((host, after)) = inner.split_once(']')
    {
        return (&server[..host.len() + 2], after.strip_prefix(':'));
    }
    match server.split_once(':') {
        Some((host, port)) if !port.contains(':') => (host, Some(port)),
        _ => (server, None),
    }
}

fn host_part(host: &str) -> Result<String, AddressError> {
    if host.is_empty() {
        return Err(AddressError::NoServer);
    }
    let bracketed = host
        .strip_prefix('[')
        .and_then(|inner| inner.strip_suffix(']'));
    if let Some(address) = bracketed
        .or(Some(host))
        .and_then(|h| h.parse::<Ipv6Addr>().ok())
    {
        return Ok(format!("[{address}]"));
    }
    // A leading dash could read as an option to the ssh program behind SFTP.
    let plain = !host.starts_with(['-', '.'])
        && host
            .chars()
            .all(|ch| ch.is_alphanumeric() || matches!(ch, '-' | '.' | '_'));
    if plain {
        Ok(host.to_owned())
    } else {
        Err(AddressError::BadServer)
    }
}

fn port_part(port: Option<&str>, default: Option<u16>) -> Result<String, AddressError> {
    let Some(port) = port else {
        return Ok(String::new());
    };
    match port.parse::<u16>() {
        Ok(0) | Err(_) => Err(AddressError::BadPort),
        Ok(port) if Some(port) == default => Ok(String::new()),
        Ok(port) => Ok(format!(":{port}")),
    }
}

fn escaped(text: &str) -> String {
    glib::Uri::escape_string(text, None, false).to_string()
}

fn folder_part(folder: &str) -> String {
    folder
        .split(['/', '\\'])
        .map(str::trim)
        .filter(|segment| !segment.is_empty())
        .map(escaped)
        .collect::<Vec<_>>()
        .join("/")
}

/// `user@`, or `DOMAIN;user@` for a Windows `DOMAIN\user`.
fn user_part(kind: ServerKind, user: Option<&str>) -> String {
    let Some(user) = user else {
        return String::new();
    };
    match user.split_once('\\') {
        Some((domain, name)) if kind == ServerKind::Windows => {
            format!("{};{}@", escaped(domain), escaped(name))
        }
        _ => format!("{}@", escaped(user)),
    }
}

fn windows_path(path: &str) -> Result<String, AddressError> {
    let (host, folder) = path.split_once(['\\', '/']).unwrap_or((path, ""));
    let host = host_part(host)?;
    Ok(format!("smb://{host}/{}", folder_part(folder)))
}

/// The plain `Host` names in an OpenSSH config, in order, skipping patterns.
pub(super) fn ssh_hosts(config: &str) -> Vec<String> {
    let mut hosts: Vec<String> = Vec::new();
    for line in config.lines() {
        let line = line.trim();
        let Some((key, values)) = line.split_once(|ch: char| ch.is_whitespace() || ch == '=')
        else {
            continue;
        };
        if !key.eq_ignore_ascii_case("host") {
            continue;
        }
        let values = values.trim_start_matches(|ch: char| ch.is_whitespace() || ch == '=');
        for host in values.split_whitespace() {
            if host_part(host).is_ok_and(|plain| plain == host) && !hosts.iter().any(|h| h == host)
            {
                hosts.push(host.to_owned());
            }
            if hosts.len() == MAX_SSH_HOSTS {
                return hosts;
            }
        }
    }
    hosts
}

#[cfg(test)]
mod tests;
