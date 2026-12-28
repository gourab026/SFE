// SPDX-License-Identifier: MIT

//! Finds the commands a repository brings along: hooks, and settings that name a
//! program. A cloned repository has none, but an unpacked or shared one can.
//!
//! The user's own settings, from their home folder or the system, are not listed.

use std::{
    ffi::OsStr,
    fs,
    os::unix::{ffi::OsStrExt, fs::PermissionsExt},
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

use super::{Git, program};

/// Settings Git runs, as section and last part, from `git help config`. Left out are
/// those of commands SFE never uses, and pagers and editors, which SFE never opens.
const PROGRAMS: &[(&str, &[&str])] = &[
    (
        "core",
        &[
            "alternaterefscommand",
            "askpass",
            "gitproxy",
            "hookspath",
            "sshcommand",
        ],
    ),
    ("credential", &["helper"]),
    ("diff", &["command", "external", "textconv"]),
    ("filter", &["clean", "process", "smudge"]),
    ("gc", &["recentobjectshook"]),
    ("gpg", &["defaultkeycommand", "program"]),
    ("hook", &["command"]),
    ("merge", &["driver"]),
    ("remote", &["receivepack", "uploadpack", "vcs"]),
    ("trailer", &["cmd", "command"]),
];

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Brought {
    Setting { key: String, value: String },
    Hook(PathBuf),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Programs {
    pub items: Vec<Brought>,
    /// Changes with the commands, with the scripts they name inside the repository,
    /// and with the repository's place.
    pub fingerprint: String,
}

struct Setting<'a> {
    of_repository: bool,
    key: &'a [u8],
    value: &'a [u8],
}

/// `None` when they cannot be read, or the repository moves its work tree elsewhere.
/// Nothing may be changed then.
pub fn brought_programs(top: &Path, cancel: &AtomicBool) -> Option<Programs> {
    let git = Git::new(program()?, top, cancel);
    let listing = git.run(
        &["config", "--includes", "--show-scope", "-z", "--list"],
        &[0],
    )?;
    let settings = parse(&listing)?;
    if settings.iter().any(|setting| setting.is("core.worktree")) {
        return None;
    }
    let common = git.run(&["rev-parse", "--git-common-dir"], &[0])?;
    let common = top.join(OsStr::from_bytes(common.trim_ascii_end()));
    let mut found = Found::new(top);
    for setting in settings.iter().filter(|setting| setting.of_repository) {
        found.setting(setting)?;
    }
    found.hooks(&hooks_folder(&settings, top, &common), &common)?;
    found.finish()
}

fn parse(listing: &[u8]) -> Option<Vec<Setting<'_>>> {
    let mut fields = listing.split(|byte| *byte == 0);
    let mut settings = Vec::new();
    while let Some(scope) = fields.next().filter(|scope| !scope.is_empty()) {
        let entry = fields.next()?;
        // A key without `=` has no value and no line break.
        let end = entry.iter().position(|byte| *byte == b'\n');
        let (key, value) = end.map_or((entry, &[][..]), |end| (&entry[..end], &entry[end + 1..]));
        if scope != b"command" {
            settings.push(Setting {
                of_repository: !matches!(scope, b"global" | b"system"),
                key,
                value,
            });
        }
    }
    Some(settings)
}

impl Setting<'_> {
    fn is(&self, name: &str) -> bool {
        self.key.eq_ignore_ascii_case(name.as_bytes())
    }

    fn names_a_program(&self) -> bool {
        let key = self.key.to_ascii_lowercase();
        let mut parts = key.split(|byte| *byte == b'.');
        let (section, last) = (parts.next(), parts.next_back());
        if section == Some(&b"submodule"[..]) {
            // Other values are plain words such as `rebase`.
            return last == Some(&b"update"[..]) && self.value.starts_with(b"!");
        }
        PROGRAMS.iter().any(|(name, lasts)| {
            section == Some(name.as_bytes())
                && lasts.iter().any(|name| last == Some(name.as_bytes()))
        })
    }
}

/// The last setting wins, whoever wrote it.
fn hooks_folder(settings: &[Setting], top: &Path, common: &Path) -> PathBuf {
    let set = settings
        .iter()
        .rfind(|setting| setting.is("core.hookspath"));
    let Some(set) = set else {
        return common.join("hooks");
    };
    let path = Path::new(OsStr::from_bytes(set.value));
    match path.strip_prefix("~") {
        Ok(rest) => std::env::home_dir().unwrap_or_default().join(rest),
        Err(_) => top.join(path),
    }
}

struct Found<'a> {
    top: &'a Path,
    items: Vec<Brought>,
    content: Vec<u8>,
}

impl<'a> Found<'a> {
    fn new(top: &'a Path) -> Self {
        let mut found = Self {
            top,
            items: Vec::new(),
            content: Vec::new(),
        };
        found.add(top.as_os_str().as_bytes());
        found
    }

    /// The length first, so that two parts never read like one.
    fn add(&mut self, bytes: &[u8]) {
        self.content
            .extend_from_slice(&(bytes.len() as u64).to_le_bytes());
        self.content.extend_from_slice(bytes);
    }

    fn setting(&mut self, setting: &Setting) -> Option<()> {
        if !setting.names_a_program() {
            return Some(());
        }
        self.add(setting.key);
        self.add(setting.value);
        for word in setting.value.split(|byte| b" \t'\"!;|&".contains(byte)) {
            let script = self.top.join(OsStr::from_bytes(word));
            if !word.is_empty() && script.starts_with(self.top) && script.is_file() {
                self.add(&fs::read(script).ok()?);
            }
        }
        self.items.push(Brought::Setting {
            key: String::from_utf8_lossy(setting.key).into_owned(),
            value: String::from_utf8_lossy(setting.value).into_owned(),
        });
        Some(())
    }

    /// Hooks in the user's own folder are theirs, unless that folder is in here.
    fn hooks(&mut self, folder: &Path, common: &Path) -> Option<()> {
        let Ok(folder) = folder.canonicalize() else {
            return Some(());
        };
        let inside = |place: &Path| {
            place
                .canonicalize()
                .is_ok_and(|place| folder.starts_with(place))
        };
        if !inside(self.top) && !inside(common) {
            return Some(());
        }
        let mut hooks = Vec::new();
        for entry in fs::read_dir(&folder).ok()? {
            let path = entry.ok()?.path();
            let metadata = fs::metadata(&path).ok()?;
            let runs = metadata.is_file() && metadata.permissions().mode() & 0o111 != 0;
            if runs && path.extension() != Some(OsStr::new("sample")) {
                hooks.push(path);
            }
        }
        hooks.sort();
        for hook in hooks {
            self.add(hook.as_os_str().as_bytes());
            self.add(&fs::read(&hook).ok()?);
            self.items.push(Brought::Hook(hook));
        }
        Some(())
    }

    fn finish(self) -> Option<Programs> {
        let fingerprint =
            glib::compute_checksum_for_data(glib::ChecksumType::Sha256, &self.content)?;
        Some(Programs {
            items: self.items,
            fingerprint: fingerprint.into(),
        })
    }
}
