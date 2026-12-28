// SPDX-License-Identifier: MIT

//! The computer SFE runs on, as seen from inside a Flatpak. There `/usr` belongs to the
//! runtime, and every outside program has to be started through `flatpak-spawn --host`.
//! Outside a Flatpak everything here leaves its input as it is.

use std::{
    ffi::{OsStr, OsString},
    fs::{self, Metadata},
    io,
    os::unix::{
        ffi::{OsStrExt, OsStringExt},
        fs::MetadataExt,
    },
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
    sync::OnceLock,
};

use rustix::process::Signal;

#[cfg(test)]
mod tests;

const INFO: &str = "/.flatpak-info";
/// Where a Flatpak sees the computer's own system folders.
const HOST: &str = "/run/host";
const SPAWN: &str = "/usr/bin/flatpak-spawn";
const SYSTEM_FOLDERS: [&str; 6] = ["/usr", "/etc", "/bin", "/sbin", "/lib", "/lib64"];
const CODECS: &str = "org.freedesktop.Platform.codecs-extra";
const MAX_LINKS: usize = 10;

/// Prints the first folder that holds the extension `$1` in one of the other arguments.
const FIND_CODECS: &str = r#"commit=$1; name=$2; shift 2
for root in "${XDG_DATA_HOME:-$HOME/.local/share}/flatpak" "$@"; do
    for folder in "$root/runtime/$name"/*/*/"$commit"/files; do
        [ -d "$folder" ] && printf %s "$folder" && exit
    done
done"#;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Flatpak {
    id: String,
    app: PathBuf,
    runtime: PathBuf,
    codecs_commit: Option<String>,
}

/// `None` when SFE doesn't run as a Flatpak.
pub fn flatpak() -> Option<&'static Flatpak> {
    static INSIDE: OnceLock<Option<Flatpak>> = OnceLock::new();
    INSIDE
        .get_or_init(|| Flatpak::parse(&fs::read_to_string(INFO).ok()?))
        .as_ref()
}

pub fn is_flatpak() -> bool {
    flatpak().is_some()
}

/// A folder on the computer's root drive. In a Flatpak, `/` is the sandbox's own.
pub fn system_drive() -> &'static Path {
    Path::new(if is_flatpak() { "/run/host/etc" } else { "/" })
}

/// The command as it has to be started. It ends when SFE does.
///
/// A `Command` doesn't tell its streams and process group, so set those afterwards.
pub fn attached(command: Command) -> Command {
    match flatpak() {
        Some(flatpak) => flatpak.spawned(&command, Ends::WithSfe),
        None => command,
    }
}

/// Like [`attached`] for a program that goes on after SFE closes, without any streams
/// when it runs outside a Flatpak.
pub fn detached(command: Command) -> Command {
    let Some(flatpak) = flatpak() else {
        return command;
    };
    let mut command = flatpak.spawned(&command, Ends::ByItself);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

/// Asks a command and everything it started to stop, sent to its process group. From a
/// Flatpak only an interrupt reaches more than the first process.
pub fn stop_signal() -> Signal {
    if is_flatpak() {
        Signal::INT
    } else {
        Signal::TERM
    }
}

/// The environment outside programs start with.
pub fn variables() -> Vec<(OsString, OsString)> {
    static OUTSIDE: OnceLock<Vec<(OsString, OsString)>> = OnceLock::new();
    if !is_flatpak() {
        return std::env::vars_os().collect();
    }
    OUTSIDE
        .get_or_init(|| {
            let mut command = attached(Command::new("env"));
            command.arg("-0").stdin(Stdio::null()).stderr(Stdio::null());
            command
                .output()
                .map(|output| parse_variables(&output.stdout))
                .unwrap_or_default()
        })
        .clone()
}

pub fn variable(name: &str) -> Option<OsString> {
    if !is_flatpak() {
        return std::env::var_os(name);
    }
    variables()
        .into_iter()
        .find_map(|(known, value)| (known == name).then_some(value))
}

fn parse_variables(listed: &[u8]) -> Vec<(OsString, OsString)> {
    listed
        .split(|byte| *byte == 0)
        .filter_map(|entry| {
            let end = entry.iter().position(|byte| *byte == b'=')?;
            Some((
                OsString::from_vec(entry[..end].to_vec()),
                OsString::from_vec(entry[end + 1..].to_vec()),
            ))
        })
        .collect()
}

/// A file on the computer, with every link on the way followed.
#[derive(Debug)]
pub struct RealFile {
    pub path: PathBuf,
    pub metadata: Metadata,
}

/// `None` when there is no such file, or it isn't a regular one.
pub fn real_file(path: &Path) -> Option<RealFile> {
    if is_flatpak() {
        return follow(Path::new(HOST), path);
    }
    let path = path.canonicalize().ok()?;
    let metadata = fs::metadata(&path).ok()?;
    metadata.is_file().then_some(RealFile { path, metadata })
}

/// Like [`fs::metadata`], for a path as the computer knows it.
pub fn metadata(path: &Path) -> io::Result<Metadata> {
    if !is_flatpak() {
        return fs::metadata(path);
    }
    real_file(path)
        .map(|file| file.metadata)
        .ok_or_else(|| io::ErrorKind::NotFound.into())
}

/// Looks for a program where the user's own search path leads.
pub fn find_program(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&variable("PATH")?)
        .filter(|folder| folder.is_absolute())
        .map(|folder| folder.join(name))
        .find(|program| {
            metadata(program).is_ok_and(|file| file.is_file() && file.mode() & 0o111 != 0)
        })
}

/// Absolute links name places on the computer, so the system can't follow them from in here.
fn follow(host: &Path, path: &Path) -> Option<RealFile> {
    let mut path = path.to_path_buf();
    for _ in 0..MAX_LINKS {
        let seen = seen_at(host, &path);
        let metadata = fs::symlink_metadata(&seen).ok()?;
        if !metadata.is_symlink() {
            return metadata.is_file().then_some(RealFile { path, metadata });
        }
        path = without_dots(&path.parent()?.join(fs::read_link(&seen).ok()?));
    }
    None
}

fn seen_at(host: &Path, path: &Path) -> PathBuf {
    if !SYSTEM_FOLDERS.iter().any(|folder| path.starts_with(folder)) {
        return path.to_path_buf();
    }
    host.join(path.strip_prefix("/").unwrap_or(path))
}

fn without_dots(path: &Path) -> PathBuf {
    path.components()
        .fold(PathBuf::new(), |mut plain, component| {
            match component {
                Component::ParentDir => {
                    plain.pop();
                }
                Component::CurDir => {}
                other => plain.push(other),
            }
            plain
        })
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Ends {
    WithSfe,
    ByItself,
}

impl Flatpak {
    #[cfg(any(test, feature = "test-support"))]
    pub fn for_test(app: &Path, runtime: &Path) -> Self {
        Self {
            id: "app.sfe.Sfe".to_owned(),
            app: app.to_path_buf(),
            runtime: runtime.to_path_buf(),
            codecs_commit: None,
        }
    }

    fn parse(info: &str) -> Option<Self> {
        let value = |key: &str| {
            info.lines()
                .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
        };
        let codecs_commit = value("runtime-extensions")
            .into_iter()
            .flat_map(|extensions| extensions.split(';'))
            .find_map(|extension| extension.strip_prefix(CODECS)?.strip_prefix('='))
            .filter(|commit| commit.bytes().all(|byte| byte.is_ascii_hexdigit()));
        Some(Self {
            id: value("name")?.to_owned(),
            app: PathBuf::from(value("app-path")?),
            runtime: PathBuf::from(value("runtime-path")?),
            codecs_commit: codecs_commit.map(str::to_owned),
        })
    }

    /// The runtime folder that has the same path in here and on the computer.
    pub fn shared_runtime_folder(&self) -> PathBuf {
        glib::user_runtime_dir().join("app").join(&self.id)
    }

    /// What starts this app again from outside.
    pub fn start_command(&self) -> [&str; 3] {
        ["flatpak", "run", &self.id]
    }

    /// The path that names `path` on the computer.
    pub fn on_host(&self, path: &Path) -> PathBuf {
        for (inside, outside) in [
            ("/app", self.app.as_path()),
            ("/usr", self.runtime.as_path()),
            (HOST, Path::new("/")),
        ] {
            if let Ok(rest) = path.strip_prefix(inside) {
                return outside.iter().chain(rest).collect();
            }
        }
        if SYSTEM_FOLDERS.iter().any(|folder| path.starts_with(folder)) {
            return self.runtime.join(path.strip_prefix("/").unwrap_or(path));
        }
        path.to_path_buf()
    }

    /// Library folders that Flatpak adds to the runtime: where each is on the computer and
    /// where programs of the runtime expect it.
    pub fn library_folders(&self) -> Vec<(PathBuf, PathBuf)> {
        let codecs = PathBuf::from(format!(
            "/usr/lib/{}-linux-gnu/codecs-extra",
            std::env::consts::ARCH
        ));
        let mut folders = vec![(self.app.join("lib"), PathBuf::from("/app/lib"))];
        folders.extend(self.codecs().map(|folder| (folder.clone(), codecs)));
        folders
    }

    fn codecs(&self) -> Option<&'static PathBuf> {
        static FOLDER: OnceLock<Option<PathBuf>> = OnceLock::new();
        FOLDER.get_or_init(|| self.find_codecs()).as_ref()
    }

    /// `/.flatpak-info` names the extension's version, but not its folder.
    fn find_codecs(&self) -> Option<PathBuf> {
        let mut search = Command::new("sh");
        search
            .args(["-c", FIND_CODECS, "sfe", self.codecs_commit.as_deref()?])
            .arg(CODECS)
            .args([&self.runtime, &self.app].map(|part| installation(part)));
        let mut search = self.spawned(&search, Ends::WithSfe);
        let found = search
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?
            .stdout;
        (!found.is_empty()).then(|| PathBuf::from(OsString::from_vec(found)))
    }

    fn spawned(&self, command: &Command, ends: Ends) -> Command {
        let mut outer = Command::new(SPAWN);
        outer.arg("--host");
        if ends == Ends::WithSfe {
            outer.arg("--watch-bus");
        }
        let folder = command
            .get_current_dir()
            .map_or_else(glib::home_dir, |folder| self.on_host(folder));
        outer.arg(option("--directory=", folder.as_os_str()));
        for (name, value) in command.get_envs() {
            outer.arg(match value {
                Some(value) => {
                    let mut pair = option("--env=", name);
                    pair.push("=");
                    pair.push(value);
                    pair
                }
                None => option("--unset-env=", name),
            });
        }
        outer.arg(command.get_program()).args(command.get_args());
        outer
    }
}

/// `<installation>/<kind>/<name>/<arch>/<branch>/<commit>/files`
fn installation(files: &Path) -> &Path {
    files.ancestors().nth(6).unwrap_or(files)
}

fn option(name: &str, value: &OsStr) -> OsString {
    let mut option = name.as_bytes().to_vec();
    option.extend_from_slice(value.as_bytes());
    OsString::from_vec(option)
}
