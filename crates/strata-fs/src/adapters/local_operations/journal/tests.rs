// SPDX-License-Identifier: MIT

use super::*;

struct Folder {
    root: tempfile::TempDir,
}

impl Folder {
    fn new() -> io::Result<Self> {
        let root = tempfile::tempdir()?;
        for name in ["from", "to"] {
            fs::create_dir(root.path().join(name))?;
        }
        Ok(Self { root })
    }

    fn header(&self) -> Header {
        let destination = self.root.path().join("to");
        let source = self.root.path().join("from").join("Photos");
        Header {
            version: VERSION,
            moving: false,
            verify: false,
            drives: vec![(destination.clone(), drive_key(&destination))],
            destination,
            items: vec![RecordedItem {
                source,
                name: "Photos".into(),
                conflict: TransferConflict::FailIfExists,
            }],
        }
    }

    fn begin(&self) -> io::Result<Journal> {
        Journal::begin_in(
            &self.root.path().join("copies"),
            &self.header(),
            &run("a", 7),
        )
    }
}

fn run(mount: &str, since: i64) -> Run {
    Run {
        mount: mount.to_owned(),
        since,
    }
}

fn stage() -> OsString {
    crate::model::hidden_names::HiddenName::Copy.fresh()
}

#[test]
fn a_running_copy_is_not_offered_and_a_cut_off_one_tells_how_far_it_got() -> io::Result<()> {
    let folder = Folder::new()?;
    let journal = folder.begin()?;
    let name = stage();
    journal.started(0);
    journal.staged(0, &name);
    let path = journal.path.clone();
    assert!(Record::open(&path).is_none(), "the copy still runs");
    drop(journal);

    let record = Record::open(&path).ok_or(io::ErrorKind::NotFound)?;

    assert_eq!(record.header, folder.header());
    assert!(record.header.drives_present());
    assert_eq!(
        record.items,
        [Progress {
            started: true,
            stages: vec![name],
            published: None,
        }]
    );
    Ok(())
}

#[test]
fn a_line_cut_off_in_the_middle_loses_only_itself() -> io::Result<()> {
    let folder = Folder::new()?;
    let journal = folder.begin()?;
    let (first, second) = (stage(), stage());
    journal.staged(0, &first);
    lock(&journal.file).write_all(br#"{"Published":{"item":0,"na"#)?;
    let path = journal.path.clone();
    drop(journal);

    let record = Record::open(&path).ok_or(io::ErrorKind::NotFound)?;
    record.journal.staged(0, &second);
    drop(record);
    let record = Record::open(&path).ok_or(io::ErrorKind::NotFound)?;

    assert_eq!(record.items[0].stages, [first, second]);
    assert_eq!(record.items[0].published, None);
    Ok(())
}

#[test]
fn names_that_lead_elsewhere_are_not_followed() -> io::Result<()> {
    let folder = Folder::new()?;
    let journal = folder.begin()?;
    for name in ["../from", "Photos", ".strata-copy-x/../../from"] {
        journal.staged(0, OsStr::new(name));
    }
    journal.published(
        0,
        Placed {
            name: "../from".into(),
            whole: true,
        },
    );
    let path = journal.path.clone();
    drop(journal);

    let record = Record::open(&path).ok_or(io::ErrorKind::NotFound)?;

    assert_eq!(record.items, [Progress::default()]);
    Ok(())
}

#[test]
fn another_drive_at_the_same_folder_is_not_taken_for_the_first() -> io::Result<()> {
    let folder = Folder::new()?;
    let mut header = folder.header();
    header.drives[0].1 = "1234-ABCD:/".to_owned();
    assert!(!header.drives_present());
    assert!(!header.destination_present());
    Ok(())
}

#[test]
fn only_one_mount_from_start_to_end_is_trusted() -> io::Result<()> {
    let folder = Folder::new()?;
    let journal = folder.begin()?;
    let path = journal.path.clone();
    drop(journal);
    let record = Record::open(&path).ok_or(io::ErrorKind::NotFound)?;

    assert_eq!(record.same_mount_since(&run("a", 9)), Some(7));
    assert_eq!(record.same_mount_since(&run("b", 9)), None);

    record.journal.run_again(&run("b", 9));
    drop(record);
    let record = Record::open(&path).ok_or(io::ErrorKind::NotFound)?;
    assert_eq!(record.same_mount_since(&run("b", 12)), None);
    Ok(())
}
