// SPDX-License-Identifier: MIT

//! One walk over a drive that adds up its folders, its kinds of files and what changed.

use std::{
    collections::BTreeMap,
    fs, io,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

use super::{CHANGED_DAYS, Count, FileKind, FolderUse, KindUse, day_of};
use crate::services::{
    KindFilter,
    disk_usage::{Found, Progress, Walk},
    projects::GENERATED,
};

pub(super) const FOLDERS_KEPT: usize = 200;
/// Where installed programs and games keep their files, whatever those are called.
const APP_ROOTS: [&str; 5] = ["/usr", "/opt", "/snap", "/nix", "/var/lib/snapd"];
const APP_FOLDERS: [&str; 5] = [
    "steamapps",
    ".wine",
    ".var/app",
    "share/flatpak",
    "lib/flatpak",
];
const APP_EXTENSIONS: [&str; 6] = ["appimage", "flatpak", "deb", "rpm", "exe", "msi"];

pub struct Request<'a> {
    /// Where the drive is mounted.
    pub root: &'a Path,
    pub home: &'a Path,
    pub now: &'a glib::DateTime,
}

/// Counts the drive at `request.root`. On the home folder's drive, the folders in the
/// home folder are counted one by one, next to the drive's other top folders.
/// `None` when `cancel` is set.
pub fn count(
    request: &Request<'_>,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(Progress),
) -> io::Result<Option<Count>> {
    let root = request.root.canonicalize()?;
    let home = request
        .home
        .canonicalize()
        .ok()
        .filter(|home| home.starts_with(&root));
    let (walk, metadata) = Walk::start(&root, cancel, progress)?;
    let top = Folder {
        metadata,
        place: Place {
            opened_up: true,
            is_personal: home.as_ref().is_none_or(|home| *home == root) && root != Path::new("/"),
            ..Place::default()
        },
        path: root,
    };
    let has_personal_files = home.is_some() || top.place.is_personal;
    let days = day_starts(request.now).filter(|_| has_personal_files);
    let counting = Counting {
        walk,
        home,
        days,
        now: request.now.to_unix(),
        pending: vec![top],
        folders: Vec::new(),
        kinds: BTreeMap::new(),
        changed: [0; CHANGED_DAYS],
    };
    Ok(counting.run(request.now))
}

/// Where a folder stands, passed on to the folders inside it.
#[derive(Clone, Copy, Default)]
struct Place {
    /// The entry in `folders` its files count for.
    listed: Option<usize>,
    /// Its folders are listed one by one.
    opened_up: bool,
    holds_apps: bool,
    /// Holds files the user works with, not ones programs keep for themselves.
    is_personal: bool,
}

struct Folder {
    path: PathBuf,
    metadata: fs::Metadata,
    place: Place,
}

struct Counting<'a> {
    walk: Walk<'a>,
    home: Option<PathBuf>,
    days: Option<[i64; CHANGED_DAYS]>,
    now: i64,
    pending: Vec<Folder>,
    folders: Vec<(PathBuf, u64)>,
    kinds: BTreeMap<FileKind, (u64, u64)>,
    changed: [u64; CHANGED_DAYS],
}

impl Counting<'_> {
    fn run(mut self, now: &glib::DateTime) -> Option<Count> {
        while let Some(folder) = self.pending.pop() {
            let before = self.walk.bytes;
            for entry in self.walk.open(&folder.path, &folder.metadata) {
                if self.walk.is_cancelled() {
                    return None;
                }
                match self.walk.found(&entry) {
                    Some(Found::Folder(metadata)) => {
                        let path = entry.path();
                        let place = self.place(&folder.place, &path);
                        self.pending.push(Folder {
                            path,
                            metadata,
                            place,
                        });
                    }
                    Some(Found::File { metadata, bytes }) => {
                        let name = entry.file_name();
                        self.file(&folder.place, name.to_str().unwrap_or_default(), bytes);
                        self.note_change(&folder.place, &metadata);
                    }
                    None => {}
                }
            }
            if let Some(listed) = folder.place.listed {
                self.folders[listed].1 += self.walk.bytes - before;
            }
        }
        Some(self.finish(now))
    }

    fn place(&mut self, parent: &Place, path: &Path) -> Place {
        let home = self.home.as_deref();
        let is_home = home == Some(path);
        let opened_up = parent.opened_up && home.is_some_and(|home| home.starts_with(path));
        let listed = if parent.opened_up && !opened_up {
            self.folders.push((path.to_path_buf(), 0));
            Some(self.folders.len() - 1)
        } else {
            parent.listed
        };
        Place {
            listed,
            opened_up,
            holds_apps: parent.holds_apps || holds_apps(path),
            is_personal: is_home || (parent.is_personal && !is_kept_by_programs(path)),
        }
    }

    fn file(&mut self, place: &Place, name: &str, bytes: u64) {
        let kind = if place.holds_apps {
            FileKind::Apps
        } else {
            kind_of(name)
        };
        let used = self.kinds.entry(kind).or_default();
        used.0 += 1;
        used.1 += bytes;
    }

    fn note_change(&mut self, place: &Place, metadata: &fs::Metadata) {
        let Some(days) = self.days.filter(|_| place.is_personal) else {
            return;
        };
        let changed = metadata.mtime();
        if changed > self.now || !metadata.is_file() {
            return;
        }
        if let Some(day) = days.iter().rposition(|start| changed >= *start) {
            self.changed[day] += 1;
        }
    }

    fn finish(self, now: &glib::DateTime) -> Count {
        let mut folders = self.folders;
        folders.sort_by(|a, b| (b.1, &a.0).cmp(&(a.1, &b.0)));
        folders.truncate(FOLDERS_KEPT);
        let mut kinds: Vec<_> = self
            .kinds
            .into_iter()
            .map(|(kind, (files, bytes))| KindUse { kind, files, bytes })
            .collect();
        kinds.sort_by(|a, b| (b.bytes, a.kind).cmp(&(a.bytes, b.kind)));
        Count {
            at: now.to_unix(),
            day: day_of(now),
            files: self.walk.files as u64,
            bytes: self.walk.bytes,
            unreadable: self.walk.unreadable as u64,
            folders: folders
                .into_iter()
                .filter_map(|(path, bytes)| {
                    let uri = glib::filename_to_uri(path, None).ok()?.to_string();
                    Some(FolderUse { uri, bytes })
                })
                .collect(),
            kinds,
            changed: self.days.map_or_else(Vec::new, |_| self.changed.to_vec()),
        }
    }
}

/// When each of the last days began, oldest first.
fn day_starts(now: &glib::DateTime) -> Option<[i64; CHANGED_DAYS]> {
    let midnight = glib::DateTime::new(
        &now.timezone(),
        now.year(),
        now.month(),
        now.day_of_month(),
        0,
        0,
        0.0,
    )
    .ok()?;
    let mut starts = [0; CHANGED_DAYS];
    for (index, start) in starts.iter_mut().enumerate() {
        let ago = (CHANGED_DAYS - 1 - index) as i32;
        *start = midnight.add_days(-ago).ok()?.to_unix();
    }
    Some(starts)
}

fn holds_apps(path: &Path) -> bool {
    APP_ROOTS.iter().any(|root| path == Path::new(root))
        || APP_FOLDERS.iter().any(|folder| path.ends_with(folder))
}

fn is_kept_by_programs(folder: &Path) -> bool {
    folder
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with('.') || GENERATED.contains(&name))
}

fn kind_of(name: &str) -> FileKind {
    match KindFilter::of_file(name) {
        Some(KindFilter::Videos) => FileKind::Videos,
        Some(KindFilter::Images) => FileKind::Pictures,
        Some(KindFilter::Audio) => FileKind::Audio,
        Some(KindFilter::Documents) => FileKind::Documents,
        Some(KindFilter::Archives) => FileKind::Archives,
        Some(KindFilter::Code) => FileKind::Code,
        _ if is_app(name) => FileKind::Apps,
        _ => FileKind::Other,
    }
}

fn is_app(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, extension)| {
        APP_EXTENSIONS
            .iter()
            .any(|known| known.eq_ignore_ascii_case(extension))
    })
}
