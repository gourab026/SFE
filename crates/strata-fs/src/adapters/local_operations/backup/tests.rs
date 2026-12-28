// SPDX-License-Identifier: MIT

use std::{collections::BTreeMap, error::Error, time::SystemTime};

use super::*;
use crate::test_support::ASYNC_MAIN_CONTEXT_DEFAULT;

type TestResult = Result<(), Box<dyn Error>>;

struct Drive {
    _root: tempfile::TempDir,
    source: PathBuf,
    drive: PathBuf,
}

impl Drive {
    fn new() -> io::Result<Self> {
        let root = tempfile::tempdir()?;
        let [source, drive] = ["Documents", "stick"].map(|name| root.path().join(name));
        fs::create_dir_all(source.join("letters"))?;
        fs::create_dir(&drive)?;
        fs::write(source.join("plan.txt"), "first plan")?;
        fs::write(source.join("letters/a.txt"), "dear a")?;
        Ok(Self {
            _root: root,
            source,
            drive,
        })
    }

    fn root(&self) -> PathBuf {
        self.drive.join("SFE Backup/desk")
    }

    fn task(&self) -> io::Result<BackupTask> {
        let folders = vec![(self.source.clone(), "Documents".to_owned())];
        BackupTask::on(&self.drive, self.root(), folders)
    }

    fn compare(&self) -> io::Result<Changes> {
        compare(&self.task()?, &AtomicBool::new(false))
            .map(|changes| changes.expect("not cancelled"))
    }

    fn back_up(&self, dated: &str) -> io::Result<Outcome> {
        let changes = self.compare()?;
        self.run(changes, dated, gio::Cancellable::new())
    }

    fn run(
        &self,
        changes: Changes,
        dated: &str,
        cancellable: gio::Cancellable,
    ) -> io::Result<Outcome> {
        let running = run(
            self.task()?,
            changes,
            dated.to_owned(),
            Rc::new(|_| {}),
            cancellable,
        );
        Ok(glib::MainContext::default().block_on(running))
    }
}

fn files(folder: &Path) -> io::Result<BTreeMap<PathBuf, String>> {
    let mut files = BTreeMap::new();
    let mut folders = vec![folder.to_path_buf()];
    while let Some(next) = folders.pop() {
        for entry in fs::read_dir(next)? {
            let path = entry?.path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let name = path.strip_prefix(folder).map_err(io::Error::other)?;
                files.insert(name.to_path_buf(), fs::read_to_string(&path)?);
            }
        }
    }
    Ok(files)
}

fn assert_files(folder: &Path, expected: &[(&str, &str)]) -> io::Result<()> {
    let expected = expected
        .iter()
        .map(|(name, contents)| (PathBuf::from(name), (*contents).to_owned()))
        .collect();
    assert_eq!(files(folder)?, expected);
    Ok(())
}

#[test]
fn a_backup_adds_new_files_and_keeps_replaced_and_deleted_ones() -> TestResult {
    let _serial = ASYNC_MAIN_CONTEXT_DEFAULT.lock()?;
    let drive = Drive::new()?;
    let changes = drive.compare()?;
    assert_eq!((changes.new_files(), changes.changed_files()), (2, 0));
    assert_eq!(changes.bytes(), 16);
    let first = drive.back_up("day 1")?;
    assert_eq!(
        (first.copied, first.stopped, first.failed),
        (2, None, vec![])
    );
    assert!(drive.compare()?.is_empty());

    fs::write(drive.source.join("plan.txt"), "second plan")?;
    fs::remove_file(drive.source.join("letters/a.txt"))?;
    fs::write(drive.source.join("letters/b.txt"), "dear b")?;
    let changes = drive.compare()?;
    assert_eq!((changes.new_files(), changes.changed_files()), (1, 1));
    assert_eq!(drive.back_up("day 2")?.copied, 2);

    assert_files(
        &drive.root(),
        &[
            ("Documents/letters/a.txt", "dear a"),
            ("Documents/letters/b.txt", "dear b"),
            ("Documents/plan.txt", "second plan"),
            ("Older versions/day 2/Documents/plan.txt", "first plan"),
        ],
    )?;
    assert!(drive.compare()?.is_empty());
    Ok(())
}

#[test]
fn a_touched_file_is_not_a_change_and_a_quiet_edit_is() -> TestResult {
    let _serial = ASYNC_MAIN_CONTEXT_DEFAULT.lock()?;
    let drive = Drive::new()?;
    drive.back_up("day 1")?;
    let touched = fs::File::options()
        .write(true)
        .open(drive.source.join("plan.txt"))?;
    touched.set_modified(SystemTime::UNIX_EPOCH)?;
    fs::write(drive.source.join("letters/a.txt"), "dear z")?;

    let changes = drive.compare()?;

    assert_eq!((changes.new_files(), changes.changed_files()), (0, 1));
    drive.run(changes, "day 2", gio::Cancellable::new())?;
    let stored = fs::metadata(drive.root().join("Documents/plan.txt"))?;
    assert_eq!(stored.modified()?, SystemTime::UNIX_EPOCH);
    Ok(())
}

#[test]
fn something_else_of_the_same_name_is_set_aside() -> TestResult {
    let _serial = ASYNC_MAIN_CONTEXT_DEFAULT.lock()?;
    let drive = Drive::new()?;
    drive.back_up("day 1")?;
    fs::remove_file(drive.source.join("plan.txt"))?;
    fs::create_dir(drive.source.join("plan.txt"))?;
    fs::write(drive.source.join("plan.txt/new"), "new")?;
    fs::remove_dir_all(drive.source.join("letters"))?;
    fs::write(drive.source.join("letters"), "a file now")?;

    let outcome = drive.back_up("day 2")?;

    assert_eq!((outcome.copied, outcome.failed), (2, vec![]));
    assert_files(
        &drive.root(),
        &[
            ("Documents/letters", "a file now"),
            ("Documents/plan.txt/new", "new"),
            ("Older versions/day 2/Documents/letters/a.txt", "dear a"),
            ("Older versions/day 2/Documents/plan.txt", "first plan"),
        ],
    )?;
    Ok(())
}

#[test]
fn a_file_that_reached_the_backup_meanwhile_is_not_replaced() -> TestResult {
    let _serial = ASYNC_MAIN_CONTEXT_DEFAULT.lock()?;
    let drive = Drive::new()?;
    let changes = drive.compare()?;
    fs::create_dir_all(drive.root().join("Documents"))?;
    fs::write(drive.root().join("Documents/plan.txt"), "someone else's")?;

    let outcome = drive.run(changes, "day 1", gio::Cancellable::new())?;

    assert!(!outcome.failed.is_empty());
    let kept = fs::read_to_string(drive.root().join("Documents/plan.txt"))?;
    assert_eq!(kept, "someone else's");
    Ok(())
}

#[test]
fn a_cancelled_backup_leaves_no_half_files_and_the_next_one_clears_up() -> TestResult {
    let _serial = ASYNC_MAIN_CONTEXT_DEFAULT.lock()?;
    let drive = Drive::new()?;
    let cancelled = gio::Cancellable::new();
    cancelled.cancel();
    let outcome = drive.run(drive.compare()?, "day 1", cancelled)?;
    assert!(outcome.cancelled);
    assert_files(&drive.root(), &[])?;

    let unfinished = drive.root().join(UNFINISHED);
    fs::create_dir_all(&unfinished)?;
    fs::write(unfinished.join("7"), "half")?;
    fs::write(unfinished.join("mine.txt"), "mine")?;
    drive.back_up("day 2")?;
    assert_files(&unfinished, &[("mine.txt", "mine")])?;
    assert!(drive.compare()?.is_empty());
    Ok(())
}

#[test]
fn nothing_is_written_where_the_drive_was() -> TestResult {
    let _serial = ASYNC_MAIN_CONTEXT_DEFAULT.lock()?;
    let drive = Drive::new()?;
    let changes = drive.compare()?;
    let gone = BackupTask {
        device: drive.task()?.device + 1,
        ..drive.task()?
    };
    assert!(compare(&gone, &AtomicBool::new(false)).is_err());
    let running = run(
        gone,
        changes,
        "day 1".into(),
        Rc::new(|_| {}),
        gio::Cancellable::new(),
    );
    let outcome = glib::MainContext::default().block_on(running);
    assert!(outcome.stopped.is_some());
    assert_files(&drive.drive, &[])?;
    Ok(())
}

#[test]
fn a_link_in_place_of_the_backup_folder_is_refused() -> TestResult {
    let _serial = ASYNC_MAIN_CONTEXT_DEFAULT.lock()?;
    let drive = Drive::new()?;
    let elsewhere = tempfile::tempdir()?;
    std::os::unix::fs::symlink(elsewhere.path(), drive.drive.join("SFE Backup"))?;
    assert!(drive.back_up("day 1")?.stopped.is_some());
    assert_files(elsewhere.path(), &[])?;
    Ok(())
}
