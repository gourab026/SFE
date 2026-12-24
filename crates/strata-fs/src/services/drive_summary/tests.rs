// SPDX-License-Identifier: MIT

use std::{
    fs,
    os::unix::fs::symlink,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, SystemTime},
};

use super::{store::Saved, *};
use crate::adapters::MountTable;

const KIB: usize = 1024;
const MIB: u64 = 1024 * 1024;

fn write(path: &Path, bytes: usize) {
    fs::create_dir_all(path.parent().expect("parent")).expect("folders");
    let noise: Vec<u8> = (0..bytes).map(|index| (index * 31 % 251) as u8).collect();
    fs::write(path, noise).expect("file");
    fs::File::open(path)
        .and_then(|file| file.sync_all())
        .expect("blocks are allocated");
}

fn changed_days_ago(path: &Path, days: u64) {
    let at = SystemTime::now() - Duration::from_secs(days * 24 * 60 * 60);
    fs::File::options()
        .write(true)
        .open(path)
        .and_then(|file| file.set_modified(at))
        .expect("modification time");
}

fn now() -> glib::DateTime {
    glib::DateTime::now_local().expect("the time")
}

fn counted(root: &Path, home: &Path) -> Count {
    let request = Request {
        root,
        home,
        now: &now(),
    };
    count(&request, &AtomicBool::new(false), &mut |_| {})
        .expect("a readable drive")
        .expect("not cancelled")
}

fn listed(count: &Count, root: &Path) -> Vec<String> {
    let root = root.canonicalize().expect("root");
    let mut names: Vec<_> = count
        .folders
        .iter()
        .map(|folder| {
            let path = folder.path().expect("a local folder");
            let inside = path.strip_prefix(&root).expect("inside the drive");
            inside.display().to_string()
        })
        .collect();
    names.sort();
    names
}

fn count_on(day: Day, folders: &[(&str, u64)]) -> Count {
    Count {
        day,
        folders: folders
            .iter()
            .map(|(uri, bytes)| FolderUse {
                uri: (*uri).to_owned(),
                bytes: *bytes,
            })
            .collect(),
        ..Count::default()
    }
}

#[test]
fn the_home_folder_is_opened_up_among_the_drives_other_folders() {
    let drive = tempfile::tempdir().expect("drive");
    let root = drive.path();
    let home = root.join("home/me");
    write(&home.join("Videos/2025/long.mkv"), 300 * KIB);
    write(&home.join("Work/plan.pdf"), 40 * KIB);
    write(&root.join("home/other/song.mp3"), 8 * KIB);
    write(&root.join("var/log/system"), 8 * KIB);

    let count = counted(root, &home);

    assert_eq!(
        listed(&count, root),
        ["home/me/Videos", "home/me/Work", "home/other", "var"]
    );
    assert!(count.folders[0].uri.ends_with("/Videos"), "largest first");
    assert!(count.folders[0].bytes >= 300 * KIB as u64);
    let together: u64 = count.folders.iter().map(|folder| folder.bytes).sum();
    assert!(together <= count.bytes);
    assert_eq!(count.files, 4);
}

#[test]
fn a_drive_without_the_home_folder_lists_its_top_folders() {
    let drive = tempfile::tempdir().expect("drive");
    let elsewhere = tempfile::tempdir().expect("home");
    write(&drive.path().join("Backup/2025/all.zip"), 20 * KIB);
    write(&drive.path().join("notes.txt"), KIB);

    let count = counted(drive.path(), elsewhere.path());

    assert_eq!(listed(&count, drive.path()), ["Backup"]);
    assert_eq!(count.changed.iter().sum::<u64>(), 2);
}

#[test]
fn files_are_grouped_by_what_they_are_and_programs_by_where_they_are() {
    let home = tempfile::tempdir().expect("home");
    let path = |name: &str| home.path().join(name);
    write(&path("clip.MKV"), KIB);
    write(&path("photo.jpg"), KIB);
    write(&path("sheet.ods"), KIB);
    write(&path("main.rs"), KIB);
    write(&path("tool.AppImage"), KIB);
    write(&path("no extension"), KIB);
    write(&path("Games/steamapps/common/intro.mp4"), KIB);

    let count = counted(home.path(), home.path());

    let files_of = |kind| {
        let used = count.kinds.iter().find(|used| used.kind == kind);
        used.map_or(0, |used| used.files)
    };
    for (kind, files) in [
        (FileKind::Videos, 1),
        (FileKind::Pictures, 1),
        (FileKind::Documents, 1),
        (FileKind::Code, 1),
        (FileKind::Apps, 2),
        (FileKind::Other, 1),
        (FileKind::Audio, 0),
    ] {
        assert_eq!(files_of(kind), files, "{kind:?}");
    }
}

#[test]
fn only_files_the_user_works_with_count_as_changed() {
    let home = tempfile::tempdir().expect("home");
    let path = |name: &str| home.path().join(name);
    write(&path("today.txt"), 1);
    write(&path("earlier/two.txt"), 1);
    changed_days_ago(&path("earlier/two.txt"), 2);
    write(&path("old.txt"), 1);
    changed_days_ago(&path("old.txt"), 40);
    write(&path(".cache/page"), 1);
    write(&path("site/node_modules/left-pad/index.js"), 1);

    let changed = counted(home.path(), home.path()).changed;

    assert_eq!(changed.len(), CHANGED_DAYS);
    assert_eq!(changed[CHANGED_DAYS - 1], 1);
    assert_eq!(changed.iter().sum::<u64>(), 2);
}

#[test]
fn links_are_not_followed_and_a_file_with_two_names_counts_once() {
    let home = tempfile::tempdir().expect("home");
    let outside = tempfile::tempdir().expect("elsewhere");
    write(&outside.path().join("big.iso"), 200 * KIB);
    symlink(outside.path(), home.path().join("link")).expect("link");
    write(&home.path().join("Videos/film.mkv"), 200 * KIB);
    fs::hard_link(
        home.path().join("Videos/film.mkv"),
        home.path().join("Videos/again.mkv"),
    )
    .expect("second name");

    let count = counted(home.path(), home.path());

    assert_eq!(listed(&count, home.path()), ["Videos"]);
    assert!(count.bytes < 300 * KIB as u64);
}

#[test]
fn a_stopped_count_gives_nothing() {
    let home = tempfile::tempdir().expect("home");
    write(&home.path().join("file"), 1);
    let cancel = AtomicBool::new(false);
    cancel.store(true, Ordering::Relaxed);
    let request = Request {
        root: home.path(),
        home: home.path(),
        now: &now(),
    };
    let stopped = count(&request, &cancel, &mut |_| {}).expect("a readable drive");
    assert_eq!(stopped, None);
}

#[test]
fn counts_are_compared_with_the_one_closest_to_a_week_before() {
    for (days, expected) in [
        (&[100][..], None),
        (&[60, 100], Some((60, false))),
        (&[92, 93, 99, 100], Some((93, true))),
        (&[99, 100], Some((99, false))),
    ] {
        let mut drive = Drive::default();
        for day in days {
            drive.add_count(count_on(*day, &[]));
        }
        let baseline = drive
            .baseline()
            .map(|baseline| (baseline.count.day, baseline.is_a_week_old));
        assert_eq!(baseline, expected, "{days:?}");
    }
}

#[test]
fn a_second_count_on_a_day_replaces_the_first() {
    let mut drive = Drive::default();
    drive.add_count(count_on(7, &[("file:///a", 1)]));
    drive.add_count(count_on(7, &[("file:///a", 2)]));
    assert_eq!(drive.counts.len(), 1);
    assert_eq!(drive.latest().expect("count").folders[0].bytes, 2);
    for day in 8..40 {
        drive.add_count(count_on(day, &[]));
    }
    assert!(drive.counts.len() < 32, "old counts are dropped");
    assert_eq!(drive.latest().expect("count").day, 39);
}

#[test]
fn growth_tells_new_folders_from_unchanged_ones() {
    let earlier = count_on(1, &[("file:///same", 9 * MIB), ("file:///more", MIB)]);
    let now = count_on(
        8,
        &[
            ("file:///same", 9 * MIB + 5),
            ("file:///more", 5 * MIB),
            ("file:///new", 1),
        ],
    );
    let growth: Vec<_> = now
        .folders
        .iter()
        .map(|folder| now.growth_since(&earlier, folder))
        .collect();
    assert_eq!(
        growth,
        [
            Some(Growth::Same),
            Some(Growth::Bigger(4 * MIB)),
            Some(Growth::New)
        ]
    );
}

#[test]
fn the_free_space_line_ends_with_what_is_free_now() {
    let mut drive = Drive::default();
    drive
        .free
        .extend([(10, 1), (75, 2), (99, 3), (100, 4), (101, 5)]);
    assert_eq!(drive.free_line(100, 9), [(75, 2), (99, 3), (100, 9)]);
}

#[test]
fn saved_drives_survive_and_a_newer_file_is_left_alone() {
    let folder = tempfile::tempdir().expect("folder");
    let path = folder.path().join("state/drives.json");
    let saved = store::edit(&path, 100, |saved| {
        let drive = saved.drives.entry("a".to_owned()).or_default();
        drive.free.extend([(3, 1), (99, 2)]);
        drive.add_count(count_on(99, &[("file:///a", 1)]));
        saved.drives.entry("b".to_owned()).or_default();
    })
    .expect("saved");
    assert_eq!(store::read(&path).expect("read"), saved);
    assert_eq!(
        saved.drives.len(),
        1,
        "a drive without records is forgotten"
    );
    assert_eq!(saved.drives["a"].free.len(), 1);

    fs::write(&path, "{ damaged").expect("damage");
    assert_eq!(store::read(&path).expect("read"), Saved::default());

    let newer = r#"{"version": 99, "drives": 5}"#;
    fs::write(&path, newer).expect("newer file");
    assert!(store::edit(&path, 100, |_| {}).is_err());
    assert_eq!(fs::read_to_string(&path).expect("file"), newer);
}

#[test]
fn a_drive_is_known_by_its_identifier_and_the_part_of_it_that_is_mounted() {
    let folder = tempfile::tempdir().expect("folder");
    let device = folder.path().join("sda1");
    fs::write(&device, "").expect("device");
    let identifiers = folder.path().join("by-uuid");
    fs::create_dir(&identifiers).expect("identifiers");
    symlink(&device, identifiers.join("1234-ABCD")).expect("identifier");
    let device = device.display();
    let mounts = MountTable::parse(format!(
        "20 1 8:1 /@ / rw - btrfs {device} rw\n\
         21 20 8:1 /@home /home rw - btrfs {device} rw\n\
         22 20 8:2 / /media/usb rw - ext4 /dev/none rw\n"
    ));
    for (path, key) in [
        ("/usr", "1234-ABCD:/@"),
        ("/home/me", "1234-ABCD:/@home"),
        ("/media/usb", "path:/media/usb"),
    ] {
        assert_eq!(
            identity::key_in(&mounts, Path::new(path), &identifiers),
            key
        );
    }
}

#[test]
fn the_trash_takes_what_is_in_it() {
    let trash = tempfile::tempdir().expect("trash");
    let cancel = AtomicBool::new(false);
    let size = || trash::size_within(trash.path(), Duration::from_secs(60), &cancel);
    assert_eq!(size(), Some(TrashSize::default()));
    write(&trash.path().join("old/film.mkv"), 100 * KIB);
    let size = size().expect("not cancelled");
    assert!(size.bytes >= 100 * KIB as u64 && !size.is_partial);
}

#[test]
fn days_change_at_local_midnight() {
    let zone = glib::TimeZone::from_identifier(Some("+02:00")).expect("time zone");
    let at = |hour| glib::DateTime::new(&zone, 2026, 12, 24, hour, 0, 0.0).expect("a time");
    assert_eq!(day_of(&at(0)), day_of(&at(23)));
    let date = date_of(day_of(&at(0))).expect("date");
    assert_eq!((date.month(), date.day_of_month()), (12, 24));
}
