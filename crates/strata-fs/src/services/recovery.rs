// SPDX-License-Identifier: MIT

//! Recovers deleted files with an installed PhotoRec. SFE never reads the drive itself.
//!
//! pkexec asks for an administrator and starts `setpriv`, which gives every privilege up again
//! before PhotoRec runs: as this user, without capabilities, in the one group that may read the
//! drive's device. So nothing is written as root, what is recovered belongs to the user, and as
//! that group is PhotoRec's primary one, the user's other processes cannot trace it.

use std::{
    fs::{DirBuilder, File},
    io::{self, Read},
    os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt},
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};

/// Only system folders: what runs as an administrator must not come from a `PATH` the user's
/// other programs can change.
const TOOL_FOLDERS: [&str; 4] = ["/usr/bin", "/usr/sbin", "/bin", "/sbin"];
/// Recovered files stop here instead of filling the drive they are saved on.
const RESERVED: u64 = 2 << 30;
/// PhotoRec asks on its screen after some errors, and spins there as nothing can answer.
const STALLED: Duration = Duration::from_secs(10 * 60);
const OUTPUT_KEPT: u64 = 64 * 1024;
const SECTOR: u64 = 512;
const GROUP_READABLE: u32 = 0o040;
/// pkexec's own exit codes: the dialog was dismissed, and not authorized.
const DISMISSED: i32 = 126;
const NOT_AUTHORIZED: i32 = 127;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kinds {
    Media,
    Documents,
    Everything,
}

impl Kinds {
    pub const ALL: [Self; 3] = [Self::Media, Self::Documents, Self::Everything];

    /// PhotoRec's names for the formats; `mov` also covers MP4 and HEIC, `zip` Office and
    /// OpenDocument files.
    fn formats(self) -> &'static [&'static str] {
        match self {
            Self::Media => &[
                "jpg", "png", "gif", "tif", "bmp", "mov", "mkv", "riff", "mp3", "flac", "ogg",
            ],
            Self::Documents => &["pdf", "doc", "zip", "rtf", "txt"],
            Self::Everything => &[],
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Scan {
    /// The space the filesystem calls free.
    Deleted,
    WholeDrive,
}

impl Scan {
    pub const ALL: [Self; 2] = [Self::Deleted, Self::WholeDrive];
}

#[derive(Clone, Debug)]
pub struct Request {
    pub device: PathBuf,
    pub mounted_at: Option<PathBuf>,
    pub save_in: PathBuf,
    /// The folder made in `save_in`, numbered when taken.
    pub folder_name: String,
    pub kinds: Kinds,
    pub scan: Scan,
}

#[derive(Debug, Eq, PartialEq)]
pub enum RecoveryError {
    MissingTools,
    NotADrive,
    SameDrive,
    /// A network folder, which PhotoRec may not write to.
    NetworkFolder,
    NoSpace,
    NotAuthorized,
    Dismissed,
    Failed(String),
}

impl From<io::Error> for RecoveryError {
    fn from(error: io::Error) -> Self {
        Self::Failed(error.to_string())
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Progress {
    pub files: usize,
    pub read: u64,
    pub size: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Ending {
    Finished,
    Stopped,
    /// The drive the files are saved on is nearly full.
    Full,
    Stalled,
}

#[derive(Debug, Eq, PartialEq)]
pub enum Status {
    /// The administrator dialog is open.
    Asking,
    Running(Progress),
    Done(Ending, usize),
    Failed(RecoveryError),
}

#[derive(Clone, Debug)]
pub struct Tools {
    pkexec: PathBuf,
    setpriv: PathBuf,
    photorec: PathBuf,
}

impl Tools {
    pub fn find() -> Option<Self> {
        let tool = |name: &str| {
            TOOL_FOLDERS
                .iter()
                .map(|folder| Path::new(folder).join(name))
                .find(|path| crate::host::metadata(path).is_ok_and(|file| file.is_file()))
        };
        Some(Self {
            pkexec: tool("pkexec")?,
            setpriv: tool("setpriv")?,
            photorec: tool("photorec")?,
        })
    }
}

/// A block device the group that owns it may read.
#[derive(Debug, Eq, PartialEq)]
struct Device {
    path: PathBuf,
    number: u64,
    group: u32,
}

impl Device {
    fn open(path: &Path) -> Result<Self, RecoveryError> {
        let path = path.canonicalize().map_err(|_| RecoveryError::NotADrive)?;
        let metadata = path.metadata().map_err(|_| RecoveryError::NotADrive)?;
        let readable = metadata.mode() & GROUP_READABLE != 0 && metadata.gid() != 0;
        if !path.starts_with("/dev") || !metadata.file_type().is_block_device() || !readable {
            return Err(RecoveryError::NotADrive);
        }
        Ok(Self {
            number: metadata.rdev(),
            group: metadata.gid(),
            path,
        })
    }

    fn kernel_folder(&self) -> Option<PathBuf> {
        Some(Path::new("/sys/class/block").join(self.path.file_name()?))
    }
}

/// Whether the volume's identifier can be a drive, before anything is read.
pub fn may_recover_from(device: &Path) -> bool {
    device.starts_with("/dev") && !device.starts_with("/dev/bus")
}

fn check_save_folder(request: &Request, device: &Device) -> Result<PathBuf, RecoveryError> {
    let folder = request.save_in.canonicalize()?;
    if folder.starts_with("/run/user") {
        return Err(RecoveryError::NetworkFolder);
    }
    let on_drive = folder.metadata()?.dev() == device.number
        || request
            .mounted_at
            .as_ref()
            .and_then(|root| root.canonicalize().ok())
            .is_some_and(|root| folder.starts_with(root));
    if on_drive {
        return Err(RecoveryError::SameDrive);
    }
    if free_space(&folder)? <= RESERVED {
        return Err(RecoveryError::NoSpace);
    }
    Ok(folder)
}

fn free_space(folder: &Path) -> io::Result<u64> {
    let space = rustix::fs::statvfs(folder)?;
    Ok(space.f_bavail.saturating_mul(space.f_frsize))
}

fn make_folder(parent: &Path, name: &str) -> io::Result<PathBuf> {
    let mut number = 1;
    loop {
        let folder = parent.join(if number == 1 {
            name.to_owned()
        } else {
            format!("{name} {number}")
        });
        match DirBuilder::new().mode(0o700).create(&folder) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists && number < 10_000 => {
                number += 1;
            }
            made => return made.map(|()| folder),
        }
    }
}

fn photorec_steps(kinds: Kinds, scan: Scan) -> String {
    let mut steps = "partition_none,fileopt,everything,".to_owned();
    if kinds.formats().is_empty() {
        steps.push_str("enable");
    } else {
        steps.push_str("disable");
        for format in kinds.formats() {
            steps.push_str(&format!(",{format},enable"));
        }
    }
    steps.push_str(match scan {
        Scan::Deleted => ",freespace,search",
        Scan::WholeDrive => ",wholespace,search",
    });
    steps
}

fn command(tools: &Tools, device: &Device, folder: &Path, request: &Request) -> Command {
    let user = rustix::process::getuid().as_raw();
    let mut command = Command::new(&tools.pkexec);
    command
        .arg("--disable-internal-agent")
        .arg(&tools.setpriv)
        .arg(format!("--reuid={user}"))
        .arg(format!("--regid={}", device.group))
        .args([
            "--clear-groups",
            "--no-new-privs",
            "--inh-caps=-all",
            "--bounding-set=-all",
            "--",
        ])
        .arg(&tools.photorec)
        .arg("/d")
        .arg(folder.join(PART_PREFIX))
        .arg("/cmd")
        .arg(&device.path)
        .arg(photorec_steps(request.kinds, request.scan))
        .env("TERM", "dumb");
    let mut command = crate::host::attached(command);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    command
}

/// PhotoRec adds `.1`, `.2` and so on, starting the next once one holds 500 files.
const PART_PREFIX: &str = "files";

/// Counts the files found. Only the newest part still changes, so the others are read once.
#[derive(Default)]
struct Found {
    earlier: usize,
    finished_parts: u32,
}

impl Found {
    fn count(&mut self, folder: &Path) -> usize {
        let part = |number: u32| folder.join(format!("{PART_PREFIX}.{number}"));
        while part(self.finished_parts + 2).is_dir() {
            self.earlier += files_in(&part(self.finished_parts + 1));
            self.finished_parts += 1;
        }
        self.earlier + files_in(&part(self.finished_parts + 1))
    }
}

fn files_in(folder: &Path) -> usize {
    std::fs::read_dir(folder).map_or(0, |entries| {
        entries
            .flatten()
            .filter(|entry| entry.file_name() != "report.xml")
            .count()
    })
}

struct Watch {
    child: Child,
    found: Found,
    ending: Option<Ending>,
    latest: Progress,
    moved: Instant,
}

/// A running scan. It is stopped when dropped, as nothing would watch its free space.
pub struct Recovery {
    folder: PathBuf,
    sectors: Option<PathBuf>,
    read_before: u64,
    size: u64,
    output: Arc<Mutex<Vec<u8>>>,
    watch: Mutex<Watch>,
}

impl Recovery {
    /// Asks for an administrator and starts the scan; blocks only for local file checks.
    pub fn start(request: &Request, tools: &Tools) -> Result<Self, RecoveryError> {
        let device = Device::open(&request.device)?;
        let save_in = check_save_folder(request, &device)?;
        let folder = make_folder(&save_in, &request.folder_name)?;
        let spawned = command(tools, &device, &folder, request).spawn();
        let mut child = match spawned {
            Ok(child) => child,
            Err(error) => {
                let _ = std::fs::remove_dir(&folder);
                return Err(error.into());
            }
        };
        let output = Arc::default();
        if let Some(screen) = child.stdout.take() {
            keep_output(screen, &output);
        }
        let kernel = device.kernel_folder();
        let sectors = kernel.as_ref().map(|folder| folder.join("stat"));
        Ok(Self {
            folder,
            read_before: sectors.as_deref().map_or(0, bytes_read),
            sectors,
            size: kernel.map_or(0, |folder| device_size(&folder.join("size"))),
            output,
            watch: Mutex::new(Watch {
                child,
                found: Found::default(),
                ending: None,
                latest: Progress::default(),
                moved: Instant::now(),
            }),
        })
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// PhotoRec ignores a polite signal while it waits for an answer, and only ever reads the
    /// drive, so it is killed.
    pub fn stop(&self) {
        end(&mut lock(&self.watch), Ending::Stopped);
    }

    /// Reads local files, so not for the main thread.
    pub fn poll(&self) -> Status {
        let mut watch = lock(&self.watch);
        match watch.child.try_wait() {
            Ok(Some(status)) => return self.finished(&mut watch, status),
            Ok(None) => {}
            Err(error) => return Status::Failed(error.into()),
        }
        if !runs_photorec(&watch.child) {
            watch.moved = Instant::now();
            return Status::Asking;
        }
        let progress = Progress {
            files: watch.found.count(&self.folder),
            read: self
                .sectors
                .as_deref()
                .map_or(0, bytes_read)
                .saturating_sub(self.read_before),
            size: self.size,
        };
        if progress != watch.latest {
            watch.latest = progress;
            watch.moved = Instant::now();
        }
        if free_space(&self.folder).is_ok_and(|free| free <= RESERVED) {
            end(&mut watch, Ending::Full);
        } else if watch.moved.elapsed() >= STALLED {
            end(&mut watch, Ending::Stalled);
        }
        Status::Running(progress)
    }

    fn finished(&self, watch: &mut Watch, status: ExitStatus) -> Status {
        let files = watch.found.count(&self.folder);
        if files == 0 {
            self.remove_empty_folder();
        }
        if let Some(ending) = watch.ending {
            return Status::Done(ending, files);
        }
        match status.code() {
            Some(DISMISSED) => return Status::Failed(RecoveryError::Dismissed),
            Some(NOT_AUTHORIZED) => return Status::Failed(RecoveryError::NotAuthorized),
            _ => {}
        }
        // PhotoRec also exits with success after these.
        if let Some(problem) = reported_problem(&lock(&self.output)) {
            return Status::Failed(RecoveryError::Failed(problem));
        }
        if status.success() {
            Status::Done(Ending::Finished, files)
        } else {
            Status::Failed(RecoveryError::Failed(status.to_string()))
        }
    }

    /// Removes only what PhotoRec leaves when it finds nothing.
    fn remove_empty_folder(&self) {
        let part = self.folder.join(format!("{PART_PREFIX}.1"));
        let _ = std::fs::remove_file(part.join("report.xml"));
        let _ = std::fs::remove_dir(part);
        let _ = std::fs::remove_dir(&self.folder);
    }
}

impl Drop for Recovery {
    fn drop(&mut self) {
        self.stop();
        let _ = lock(&self.watch).child.try_wait();
    }
}

fn end(watch: &mut Watch, ending: Ending) {
    watch.ending.get_or_insert(ending);
    let _ = watch.child.kill();
}

/// pkexec replaces itself with setpriv and then PhotoRec once an administrator agreed.
fn runs_photorec(child: &Child) -> bool {
    std::fs::read_to_string(format!("/proc/{}/comm", child.id()))
        .is_ok_and(|name| name.trim_end() == "photorec")
}

fn keep_output(screen: impl Read + Send + 'static, output: &Arc<Mutex<Vec<u8>>>) {
    let output = output.clone();
    std::thread::spawn(move || {
        let mut screen = screen;
        let mut kept = Vec::new();
        let _ = screen.by_ref().take(OUTPUT_KEPT).read_to_end(&mut kept);
        *lock(&output) = kept;
        let _ = io::copy(&mut screen, &mut io::sink());
    });
}

fn reported_problem(output: &[u8]) -> Option<String> {
    String::from_utf8_lossy(output)
        .split(['\r', '\n'])
        .map(str::trim)
        .find(|line| {
            ["syntax error", "Unable to open", "No harddisk found"]
                .iter()
                .any(|problem| line.contains(problem))
        })
        .map(|line| line.chars().take(200).collect())
}

fn bytes_read(stat: &Path) -> u64 {
    std::fs::read_to_string(stat)
        .ok()
        .and_then(|fields| fields.split_whitespace().nth(2)?.parse::<u64>().ok())
        .map_or(0, |sectors| sectors.saturating_mul(SECTOR))
}

fn device_size(size: &Path) -> u64 {
    let mut text = String::new();
    File::open(size)
        .and_then(|file| file.take(32).read_to_string(&mut text))
        .ok()
        .and_then(|_| text.trim().parse::<u64>().ok())
        .map_or(0, |sectors| sectors.saturating_mul(SECTOR))
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
mod tests;
