// SPDX-License-Identifier: MIT

//! Plug in and back up: offers a backup when a drive that has one is connected.

use std::{
    cell::{Cell, OnceCell, RefCell},
    collections::HashSet,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use gtk::{gio, gio::prelude::*, glib};

use crate::{
    adapters::backup::{BackupTask, Changes, compare},
    i18n::{self, tr},
    services::{
        backup::{Backups, DriveBackup, is_recognizable},
        drive_summary::drive_key,
        file_activity::{self, Notice},
    },
    storage::writer::{self, Policy},
    ui::{
        browser::BrowserView, disk_space, modal::show_error_dialog, notice, projects::NOTICE_TIME,
    },
};

mod running;
mod setup;

const FILE_NAME: &str = "backups.toml";
/// A drive's folder is there a moment after the drive is.
const SETTLED: Duration = Duration::from_secs(3);
/// A drive that stays connected is only asked about once a day.
const A_DAY: i64 = 24 * 60 * 60;

type View = Box<dyn Fn() -> Option<BrowserView>>;

#[derive(Default)]
struct Hub {
    backups: RefCell<Option<Backups>>,
    windows: RefCell<Vec<View>>,
    monitor: OnceCell<gio::VolumeMonitor>,
    /// Drives being compared, asked about or backed up.
    busy: RefCell<HashSet<PathBuf>>,
    checked_start: Cell<bool>,
}

thread_local! {
    static HUB: Hub = Hub::default();
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct ConnectedDrive {
    pub(super) path: PathBuf,
    pub(super) name: String,
}

impl ConnectedDrive {
    pub(super) fn of(mount: &gio::Mount) -> Option<Self> {
        let path = mount.root().path()?;
        let is_remote = crate::adapters::mount_watch::latest().is_remote_share(&path)
            || disk_space::is_network_mount(&path);
        (!is_remote).then(|| Self {
            path,
            name: mount.name().to_string(),
        })
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Reason {
    /// Someone waits for the answer, also when there is nothing to do.
    Asked,
    PluggedIn,
    Started,
}

fn path() -> PathBuf {
    crate::storage::config_directory().join(FILE_NAME)
}

fn read() -> Backups {
    std::fs::read_to_string(path())
        .ok()
        .and_then(|contents| toml::from_str(&contents).ok())
        .unwrap_or_default()
}

fn backups() -> Backups {
    HUB.with(|hub| hub.backups.borrow_mut().get_or_insert_with(read).clone())
}

fn change(apply: impl FnOnce(&mut Backups)) {
    let mut backups = backups();
    apply(&mut backups);
    match toml::to_string(&backups) {
        Ok(contents) => drop(writer::save(
            path(),
            Some(contents.into_bytes()),
            Policy::State,
            Some("unable to save which folders are backed up"),
        )),
        Err(error) => tracing::warn!(%error, "which folders are backed up was not saved"),
    }
    HUB.with(|hub| hub.backups.replace(Some(backups)));
}

fn now() -> i64 {
    glib::real_time() / 1_000_000
}

/// Asks in `view`'s window, now and whenever a drive is connected.
pub(super) fn follow(view: impl Fn() -> Option<BrowserView> + 'static) {
    HUB.with(|hub| {
        hub.windows.borrow_mut().push(Box::new(view));
        let monitor = hub.monitor.get_or_init(|| {
            let monitor = gio::VolumeMonitor::get();
            monitor.connect_mount_added(|_, mount| check_soon(mount, Reason::PluggedIn));
            monitor
        });
        if !hub.checked_start.replace(true) {
            for mount in monitor.mounts() {
                check_soon(&mount, Reason::Started);
            }
        }
    });
}

fn check_soon(mount: &gio::Mount, reason: Reason) {
    let mount = mount.clone();
    glib::timeout_add_local_once(SETTLED, move || {
        if !backups().is_empty()
            && let Some(drive) = ConnectedDrive::of(&mount)
        {
            check(drive, reason);
        }
    });
}

fn open_view() -> Option<BrowserView> {
    HUB.with(|hub| {
        let mut windows = hub.windows.borrow_mut();
        windows.retain(|view| view().is_some());
        windows.iter().find_map(|view| view())
    })
}

fn set_busy(drive: &ConnectedDrive) -> bool {
    HUB.with(|hub| hub.busy.borrow_mut().insert(drive.path.clone()))
}

fn set_free(drive: &ConnectedDrive) {
    HUB.with(|hub| hub.busy.borrow_mut().remove(&drive.path));
}

struct Missing {
    key: String,
    task: BackupTask,
    changes: Changes,
    /// Bytes the drive has room for, where it says so.
    room: Option<u64>,
}

/// `Ok(None)` for a drive without a backup, one that was backed up lately, or a stopped check.
fn look(
    drive: &Path,
    backups: &Backups,
    (reason, now): (Reason, i64),
    cancel: &AtomicBool,
) -> std::io::Result<Option<Missing>> {
    let key = drive_key(drive);
    let is_due = |backup: &&DriveBackup| {
        reason != Reason::Started || now.saturating_sub(backup.finished) >= A_DAY
    };
    let Some(backup) = backups.drive(&key).filter(is_due) else {
        return Ok(None);
    };
    let task = BackupTask::on(drive, backup.root(drive), backup.folders())?;
    let room = disk_space::usage_for_path(drive).map(|(_, free)| free);
    Ok(compare(&task, cancel)?.map(|changes| Missing {
        key,
        task,
        changes,
        room,
    }))
}

/// Stops reading the drive once it is about to be ejected.
fn stop_on_release(drive: &Path, cancel: Arc<AtomicBool>) -> file_activity::Subscription {
    let drive = drive.to_path_buf();
    file_activity::observe(move |notice| {
        if matches!(notice, Notice::Releasing(roots) if roots.contains(&drive)) {
            cancel.store(true, Ordering::Relaxed);
        }
    })
}

fn say(text: &str) {
    if let Some(view) = open_view() {
        notice::show_status(&view.overlay(), text, NOTICE_TIME);
    }
}

fn check(drive: ConnectedDrive, reason: Reason) {
    if !set_busy(&drive) {
        return;
    }
    if reason == Reason::Asked {
        say(&tr("Comparing your folders with the backup…"));
    }
    glib::spawn_future_local(async move {
        let cancel = Arc::new(AtomicBool::new(false));
        let _watched = stop_on_release(&drive.path, cancel.clone());
        let (path, backups) = (drive.path.clone(), backups());
        let at = (reason, now());
        let looked = gio::spawn_blocking(move || look(&path, &backups, at, &cancel)).await;
        match looked {
            Ok(Ok(Some(missing))) if !missing.changes.is_empty() => return ask(drive, missing),
            Ok(Ok(Some(missing))) if reason == Reason::Asked => say(&up_to_date(&missing.changes)),
            Ok(Err(error)) => {
                tracing::warn!(%error, "a backup could not be compared");
                if reason == Reason::Asked
                    && let Some(view) = open_view()
                {
                    let title = tr("The backup could not be checked");
                    show_error_dialog(&view.overlay(), &title, &error.to_string());
                }
            }
            _ => {}
        }
        set_free(&drive);
    });
}

fn up_to_date(changes: &Changes) -> String {
    let text = tr("Everything is backed up.");
    match changes.left_out {
        0 => text,
        left_out => i18n::join_sentences(&text, &i18n::count("backup_left_out", left_out)),
    }
}

fn question(drive: &ConnectedDrive, changes: &Changes) -> String {
    let parts = [
        ("backup_new", changes.new_files()),
        ("backup_changed", changes.changed_files()),
    ];
    let parts = parts.into_iter().filter(|(_, files)| *files > 0);
    let changes = i18n::list(parts.map(|(kind, files)| i18n::count(kind, files)));
    rust_i18n::t!(
        "%{changes}. Back up to “%{drive}”?",
        changes = changes,
        drive = drive.name
    )
    .into_owned()
}

fn ask(drive: ConnectedDrive, missing: Missing) {
    let Some(view) = open_view() else {
        return set_free(&drive);
    };
    let text = question(&drive, &missing.changes);
    let missing = Rc::new(Cell::new(Some(missing)));
    let (choosing, starting, later) = (drive.clone(), drive.clone(), drive);
    let overlay = view.overlay();
    let anchor = overlay.clone();
    notice::show_question(
        &overlay,
        &text,
        notice::Answers {
            first: (
                &tr("Choose folders…"),
                Box::new(move || {
                    set_free(&choosing);
                    set_up(&anchor, &choosing);
                }),
            ),
            main: (
                &tr("Back up"),
                Box::new(move || {
                    if let Some(missing) = missing.take() {
                        start(&starting, missing);
                    }
                }),
            ),
            later: Box::new(move || set_free(&later)),
        },
    );
}

fn start(drive: &ConnectedDrive, missing: Missing) {
    let Some(view) = open_view() else {
        return set_free(drive);
    };
    let needed = missing.changes.bytes();
    if let Some(room) = missing.room.filter(|room| *room < needed) {
        set_free(drive);
        let detail = rust_i18n::t!(
            "The backup needs %{needed} and “%{drive}” has %{room} left. Older versions of your files are in “Older versions” on the drive.",
            needed = i18n::file_size(needed),
            room = i18n::file_size(room),
            drive = drive.name
        );
        show_error_dialog(
            &view.overlay(),
            &tr("Not enough room for the backup"),
            &detail,
        );
        return;
    }
    let (key, ended) = (missing.key.clone(), drive.clone());
    running::start(&view.overlay(), drive, missing, move |is_complete| {
        set_free(&ended);
        if is_complete {
            change(|backups| backups.note_finished(&key, now()));
        }
    });
}

/// Opens the choice of folders for the drive, then compares them.
pub(super) fn set_up(anchor: &impl IsA<gtk::Widget>, drive: &ConnectedDrive) {
    let (anchor, drive) = (anchor.as_ref().downgrade(), drive.clone());
    glib::spawn_future_local(async move {
        let path = drive.path.clone();
        let key = gio::spawn_blocking(move || drive_key(&path)).await;
        let (Ok(key), Some(anchor)) = (key, anchor.upgrade()) else {
            return;
        };
        if !is_recognizable(&key) {
            show_error_dialog(
                &anchor,
                &tr("This drive can't be used for backups"),
                &tr("It has no ID, so SFE can't recognize it when you plug it in again."),
            );
            return;
        }
        let chosen = backups()
            .drive(&key)
            .map(DriveBackup::sources)
            .unwrap_or_default();
        let saving = drive.clone();
        setup::show(&anchor, (&drive.path, &drive.name), chosen, move |chosen| {
            change(|backups| backups.set(&key, &glib::host_name(), &chosen));
            if !chosen.is_empty() {
                check(saving.clone(), Reason::Asked);
            }
        });
    });
}
