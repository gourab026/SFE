// SPDX-License-Identifier: MIT

//! Puts an AppImage in `~/Applications` with an entry in the app menu, and takes both away
//! again. An entry is only ever written, replaced or removed when SFE made it.

use std::{
    ffi::OsString,
    fs, io,
    io::Write,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

use gio::prelude::*;
use rustix::fs::{Access, CWD, RenameFlags};

use super::{Failure, Found, launcher};

const ENTRY_PREFIX: &str = "sfe-appimage-";
const STAGE_PREFIX: &str = ".sfe-appimage-";
const MAX_ENTRY_BYTES: u64 = 1024 * 1024;
const MAX_NAMES: usize = 1000;

/// Where installed apps and their entries are kept.
#[derive(Clone, Debug)]
pub struct Places {
    pub apps: PathBuf,
    entries: PathBuf,
    icons: PathBuf,
    trash: fn(&Path) -> io::Result<()>,
}

/// An app with an entry in the app menu.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Installed {
    pub name: String,
    pub path: PathBuf,
    pub entry: PathBuf,
    /// Whether SFE put it there, and may take it away again.
    pub own: bool,
}

impl Default for Places {
    fn default() -> Self {
        let data = glib::user_data_dir();
        Self {
            // The folder other AppImage tools use as well.
            apps: glib::home_dir().join("Applications"),
            entries: data.join("applications"),
            icons: data.join("sfe").join("appimages"),
            trash: move_to_trash,
        }
    }
}

impl Places {
    /// The entry that starts the AppImage at `path`, whichever tool made it; one made by SFE
    /// comes first. Blocks.
    pub fn installed_at(&self, path: &Path) -> Option<Installed> {
        self.own_at(path).or_else(|| self.find(path, |_| true))
    }

    /// The app SFE installed whose AppImage is at `path`.
    pub fn own_at(&self, path: &Path) -> Option<Installed> {
        self.find(path, |name| name.starts_with(ENTRY_PREFIX))
            .filter(|installed| installed.own)
    }

    fn find(&self, path: &Path, reads: impl Fn(&str) -> bool) -> Option<Installed> {
        fs::read_dir(&self.entries)
            .ok()?
            .flatten()
            .map(|entry| entry.path())
            .filter(|entry| entry.extension().is_some_and(|kind| kind == "desktop"))
            .filter(|entry| reads(&entry.file_name().unwrap_or_default().to_string_lossy()))
            .filter_map(|entry| read_installed(&entry))
            .find(|installed| same_file(&installed.path, path))
    }

    /// The version of the same app that SFE installed before.
    pub fn earlier_version(&self, found: &Found) -> Option<Installed> {
        read_installed(&self.entry_path(found))
            .filter(|installed| installed.own && installed.path.exists())
    }

    /// Moves the AppImage into the apps folder and writes its entry. An earlier version goes
    /// to the trash last, so that a failure leaves it working. Blocks.
    pub fn install(&self, found: &Found) -> Result<Installed, Failure> {
        fs::create_dir_all(&self.apps)?;
        fs::create_dir_all(&self.entries)?;
        ensure_allows_programs(&self.apps)?;
        let wanted = self.apps.join(file_name(found));
        if wanted.to_str().is_none() {
            return Err(io::Error::from(io::ErrorKind::InvalidFilename).into());
        }
        let earlier = self
            .earlier_version(found)
            .filter(|earlier| !same_file(&earlier.path, &found.path));
        let path = place(&found.path, &wanted)?;
        let icon = self.write_icon(found);
        let contents =
            found
                .details
                .entry(&path.to_string_lossy(), icon.as_deref(), &found.variables);
        let entry = self.entry_path(found);
        write_whole(&entry, contents.as_bytes())?;
        if let Some(earlier) = earlier
            && let Err(error) = (self.trash)(&earlier.path)
        {
            tracing::warn!(%error, "the earlier version stays beside the new one");
        }
        if found.details.has_file_types() {
            self.refresh_file_types();
        }
        Ok(Installed {
            name: found.details.name.clone(),
            path,
            entry,
            own: true,
        })
    }

    /// Moves the AppImage to the trash and removes its entry. Blocks.
    pub fn uninstall(&self, installed: &Installed) -> io::Result<()> {
        if installed.path.symlink_metadata().is_ok() {
            (self.trash)(&installed.path)?;
        }
        fs::remove_file(&installed.entry)?;
        if let Some(id) = installed.entry.file_stem() {
            let _ = fs::remove_file(self.icon_path(&id.to_string_lossy()));
        }
        self.refresh_file_types();
        Ok(())
    }

    fn entry_path(&self, found: &Found) -> PathBuf {
        self.entries
            .join(format!("{ENTRY_PREFIX}{}.desktop", found.details.id))
    }

    fn icon_path(&self, id: &str) -> PathBuf {
        self.icons.join(format!("{id}.png"))
    }

    /// An app without its icon is still installed.
    fn write_icon(&self, found: &Found) -> Option<String> {
        let icon = found.details.icon.as_ref()?;
        let path = self.icon_path(&format!("{ENTRY_PREFIX}{}", found.details.id));
        fs::create_dir_all(&self.icons)
            .and_then(|()| write_whole(&path, icon))
            .inspect_err(|error| tracing::warn!(%error, "unable to save the app's icon"))
            .ok()?;
        path.to_str().map(str::to_owned)
    }

    /// Lets the app be offered for the files it opens; desktops without the tool find out
    /// by themselves.
    fn refresh_file_types(&self) {
        let Some(tool) = glib::find_program_in_path("update-desktop-database") else {
            return;
        };
        let updated = std::process::Command::new(tool)
            .arg("-q")
            .arg(&self.entries)
            .status();
        if let Err(error) = updated {
            tracing::debug!(%error, "unable to update the desktop database");
        }
    }
}

/// Also through links, such as a shortcut to an app or a linked home folder.
fn same_file(first: &Path, second: &Path) -> bool {
    first == second
        || matches!((first.canonicalize(), second.canonicalize()), (Ok(first), Ok(second)) if first == second)
}

fn read_installed(entry: &Path) -> Option<Installed> {
    if entry.metadata().ok()?.len() > MAX_ENTRY_BYTES {
        return None;
    }
    let listed = launcher::read_entry(&fs::read_to_string(entry).ok()?)?;
    Some(Installed {
        name: listed.name,
        path: listed.program.into(),
        entry: entry.to_path_buf(),
        own: listed.own,
    })
}

fn file_name(found: &Found) -> OsString {
    found.path.file_name().map_or_else(
        || format!("{}.AppImage", found.details.id).into(),
        |name| name.to_string_lossy().into_owned().into(),
    )
}

pub(super) fn make_executable(path: &Path) -> Result<(), Failure> {
    let mode = fs::metadata(path)?.permissions().mode();
    let runnable = mode | 0o100 | ((mode & 0o044) >> 2);
    if runnable != mode {
        fs::set_permissions(path, fs::Permissions::from_mode(runnable))?;
    }
    ensure_runs(path)
}

/// Fails on drives that keep no permissions or allow no programs.
fn ensure_runs(path: &Path) -> Result<(), Failure> {
    rustix::fs::access(path, Access::EXEC_OK).map_err(|_| Failure::ProgramsForbidden)
}

fn ensure_allows_programs(folder: &Path) -> Result<(), Failure> {
    let probe = tempfile::Builder::new()
        .prefix(STAGE_PREFIX)
        .tempfile_in(folder)?;
    make_executable(probe.path())
}

/// Moves `source` to `wanted` or the next free name beside it, never over another file.
fn place(source: &Path, wanted: &Path) -> Result<PathBuf, Failure> {
    if source == wanted {
        make_executable(source)?;
        return Ok(wanted.to_path_buf());
    }
    let link = source.symlink_metadata()?.is_symlink();
    if !link
        && make_executable(source).is_ok()
        && let Ok(moved) = at_free_name(wanted, |target| rename_new(source, target))
    {
        return Ok(moved);
    }
    let placed = copy(source, wanted)?;
    // The app is installed either way; a read-only folder just keeps its file.
    if !link && let Err(error) = fs::remove_file(source) {
        tracing::info!(%error, "the installed AppImage also stays where it was");
    }
    Ok(placed)
}

fn copy(source: &Path, wanted: &Path) -> io::Result<PathBuf> {
    let folder = wanted.parent().unwrap_or(Path::new("/"));
    let mut stage = tempfile::Builder::new()
        .prefix(STAGE_PREFIX)
        .tempfile_in(folder)?;
    io::copy(&mut fs::File::open(source)?, stage.as_file_mut())?;
    stage
        .as_file()
        .set_permissions(fs::Permissions::from_mode(0o755))?;
    stage.as_file().sync_all()?;
    let path = stage.path().to_path_buf();
    let placed = at_free_name(wanted, |target| rename_new(&path, target))?;
    // Nothing is left at the stage's own name.
    let _ = stage.into_temp_path().keep();
    Ok(placed)
}

fn at_free_name(
    wanted: &Path,
    mut attempt: impl FnMut(&Path) -> io::Result<()>,
) -> io::Result<PathBuf> {
    let stem = wanted.file_stem().unwrap_or_default().to_string_lossy();
    let extension = wanted
        .extension()
        .map(|extension| format!(".{}", extension.to_string_lossy()))
        .unwrap_or_default();
    for number in 0..MAX_NAMES {
        let target = match number {
            0 => wanted.to_path_buf(),
            _ => wanted.with_file_name(format!("{stem}-{number}{extension}")),
        };
        match attempt(&target) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            result => return result.map(|()| target),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

fn rename_new(source: &Path, target: &Path) -> io::Result<()> {
    match rustix::fs::renameat_with(CWD, source, CWD, target, RenameFlags::NOREPLACE) {
        // Some file systems know no such rename; an empty file takes the name first there.
        Err(rustix::io::Errno::INVAL | rustix::io::Errno::NOSYS) => {
            fs::File::create_new(target)?;
            fs::rename(source, target).inspect_err(|_| {
                let _ = fs::remove_file(target);
            })
        }
        result => Ok(result?),
    }
}

fn write_whole(path: &Path, contents: &[u8]) -> io::Result<()> {
    let folder = path.parent().unwrap_or(Path::new("/"));
    let mut stage = tempfile::NamedTempFile::new_in(folder)?;
    stage.write_all(contents)?;
    stage
        .as_file()
        .set_permissions(fs::Permissions::from_mode(0o644))?;
    stage.persist(path).map_err(|error| error.error)?;
    Ok(())
}

fn move_to_trash(path: &Path) -> io::Result<()> {
    gio::File::for_path(path)
        .trash(gio::Cancellable::NONE)
        .map_err(|error| io::Error::other(crate::services::gio_error_message(&error)))
}

#[cfg(test)]
mod tests;
