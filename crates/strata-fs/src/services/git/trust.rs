// SPDX-License-Identifier: MIT

//! Finds what a repository brings along that could do harm: hooks, settings that name a
//! program, and settings that lead the connection to a server elsewhere. A cloned
//! repository has none, but an unpacked or shared one can.
//!
//! The user's own settings, from their home folder or the system, are not listed.

use std::{
    ffi::OsStr,
    fs,
    os::unix::{ffi::OsStrExt, fs::PermissionsExt},
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

use super::{Git, git_folder, program};

/// Settings that name a program, or that decide where a sign-in goes, as section and last
/// part, from `git help config`. Left out are those of commands SFE never uses, and pagers
/// and editors, which SFE never opens.
const ASKED_ABOUT: &[(&str, &[&str])] = &[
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
    (
        "http",
        &[
            "cookiefile",
            "curloptresolve",
            "proxy",
            "sslcainfo",
            "sslcapath",
            "sslverify",
        ],
    ),
    ("merge", &["driver"]),
    ("remote", &["proxy", "receivepack", "uploadpack", "vcs"]),
    ("trailer", &["cmd", "command"]),
];

/// Repositories inside one another, more than which are not looked through.
const DEEPEST: usize = 8;
/// The list of all files Git knows.
const MAX_FILE_LIST: u64 = 256 * 1024 * 1024;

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
    let mut found = Found::default();
    found.repository(top, &mut Vec::new(), cancel)?;
    found.finish()
}

/// The repositories in `top` that Git looks into when it compares files.
fn checked_out_submodules(git: &mut Git, top: &Path) -> Option<Vec<PathBuf>> {
    git.max_output = MAX_FILE_LIST;
    let listing = git.run(&["ls-files", "--stage", "-z"], &[0])?;
    let submodules = listing
        .split(|byte| *byte == 0)
        .filter(|entry| entry.starts_with(b"160000 "))
        .filter_map(|entry| entry.splitn(2, |byte| *byte == b'\t').nth(1))
        .map(|name| PathBuf::from(OsStr::from_bytes(name)))
        .filter(|name| git_folder(&top.join(name)).is_some_and(|folder| folder.is_dir()));
    Some(submodules.collect())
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

    fn needs_a_yes(&self) -> bool {
        let key = self.key.to_ascii_lowercase();
        let mut parts = key.split(|byte| *byte == b'.');
        let (section, last) = (parts.next(), parts.next_back());
        if section == Some(&b"submodule"[..]) {
            // Other values are plain words such as `rebase`.
            return last == Some(&b"update"[..]) && self.value.starts_with(b"!");
        }
        ASKED_ABOUT.iter().any(|(name, lasts)| {
            section == Some(name.as_bytes())
                && lasts.iter().any(|name| last == Some(name.as_bytes()))
        })
    }
}

/// The folder of the hooks, and whether the user chose it. The last setting wins, whoever
/// wrote it.
fn hooks_folder(settings: &[Setting], top: &Path, common: &Path) -> (PathBuf, bool) {
    let set = settings
        .iter()
        .rfind(|setting| setting.is("core.hookspath"));
    let Some(set) = set else {
        return (common.join("hooks"), false);
    };
    let path = Path::new(OsStr::from_bytes(set.value));
    let folder = match path.strip_prefix("~") {
        Ok(rest) => std::env::home_dir().unwrap_or_default().join(rest),
        Err(_) => top.join(path),
    };
    (folder, !set.of_repository)
}

#[derive(Default)]
struct Found {
    items: Vec<Brought>,
    content: Vec<u8>,
}

impl Found {
    /// `within` names the submodules that lead to `top`.
    fn repository(
        &mut self,
        top: &Path,
        within: &mut Vec<PathBuf>,
        cancel: &AtomicBool,
    ) -> Option<()> {
        let mut git = Git::new(program()?, top, cancel);
        let listing = git.run(
            &["config", "--includes", "--show-scope", "-z", "--list"],
            &[0],
        )?;
        let settings = parse(&listing)?;
        // Git itself sets it in a submodule.
        if within.is_empty() && settings.iter().any(|setting| setting.is("core.worktree")) {
            return None;
        }
        let common = git.run(&["rev-parse", "--git-common-dir"], &[0])?;
        let common = top.join(OsStr::from_bytes(common.trim_ascii_end()));
        self.add(top.as_os_str().as_bytes());
        for setting in settings.iter().filter(|setting| setting.of_repository) {
            self.setting(setting, top, within)?;
        }
        let (folder, users_own) = hooks_folder(&settings, top, &common);
        self.hooks(&folder, users_own.then_some([top, common.as_path()]))?;
        for submodule in checked_out_submodules(&mut git, top)? {
            if within.len() == DEEPEST {
                return None;
            }
            let place = top.join(&submodule);
            within.push(submodule);
            self.repository(&place, within, cancel)?;
            within.pop();
        }
        Some(())
    }

    /// The length first, so that two parts never read like one.
    fn add(&mut self, bytes: &[u8]) {
        self.content
            .extend_from_slice(&(bytes.len() as u64).to_le_bytes());
        self.content.extend_from_slice(bytes);
    }

    fn setting(&mut self, setting: &Setting, top: &Path, within: &[PathBuf]) -> Option<()> {
        // SFE turns it off, but not in a submodule. `true` starts Git's own watcher.
        let watcher = !within.is_empty()
            && setting.is("core.fsmonitor")
            && !matches!(setting.value, b"true" | b"false");
        if !watcher && !setting.needs_a_yes() {
            return Some(());
        }
        self.add(setting.key);
        self.add(setting.value);
        for word in setting.value.split(|byte| b" \t'\"!;|&".contains(byte)) {
            let script = top.join(OsStr::from_bytes(word));
            if !word.is_empty() && script.starts_with(top) && script.is_file() {
                self.add(&fs::read(script).ok()?);
            }
        }
        let mut key = String::from_utf8_lossy(setting.key).into_owned();
        if !within.is_empty() {
            let place: PathBuf = within.iter().collect();
            key = format!("{key} ({})", place.display());
        }
        self.items.push(Brought::Setting {
            key,
            value: String::from_utf8_lossy(setting.value).into_owned(),
        });
        Some(())
    }

    /// Hooks in a folder the user chose are theirs, unless it lies in one of `ours`. Any
    /// other folder counts wherever it is, since a link can lead out of the repository.
    fn hooks(&mut self, folder: &Path, ours: Option<[&Path; 2]>) -> Option<()> {
        let Ok(folder) = folder.canonicalize() else {
            return Some(());
        };
        let inside = |place: &Path| {
            place
                .canonicalize()
                .is_ok_and(|place| folder.starts_with(place))
        };
        if ours.is_some_and(|ours| !ours.into_iter().any(inside)) {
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
