// SPDX-License-Identifier: MIT

//! Pastes that were cut off, and what Continue and Discard make of them.

use std::collections::{BTreeMap, HashSet};

use super::super::journal::{claimed_stages, set_folder_for_test};
use super::fs_quirks::{Op, Support};
use super::*;
use crate::services::{ContinueCopyRequest, InterruptedCopy};

type Tree = BTreeMap<PathBuf, Vec<u8>>;

struct Drives {
    root: tempfile::TempDir,
    sources: PathBuf,
    destination: PathBuf,
}

impl Drives {
    fn new() -> io::Result<Self> {
        let root = tempfile::tempdir()?;
        let [sources, destination, records] =
            ["sources", "destination", "records"].map(|name| root.path().join(name));
        for folder in [&sources, &destination] {
            fs::create_dir(folder)?;
        }
        set_folder_for_test(Some(records));
        Ok(Self {
            root,
            sources,
            destination,
        })
    }

    fn folder(&self) -> io::Result<PathBuf> {
        let folder = self.sources.join("folder");
        fs::create_dir_all(folder.join("inner"))?;
        for (index, name) in ["a", "b", "inner/c", "inner/d"].into_iter().enumerate() {
            let contents = format!("{name} ").repeat(700 * (index + 1));
            fs::write(folder.join(name), contents)?;
        }
        Ok(folder)
    }

    fn files(&self, count: usize) -> io::Result<Vec<PathBuf>> {
        (0..count)
            .map(|index| {
                let path = self.sources.join(format!("file {index}"));
                fs::write(&path, format!("{index} ").repeat(900)).map(|()| path)
            })
            .collect()
    }

    fn paste(&self, items: &[PathBuf], choice: Choice) -> Vec<OperationEvent> {
        paste_events(PasteRequest {
            id: OperationRequestId(5200),
            destination: Location::local(&self.destination),
            items: items
                .iter()
                .map(|source| PasteItem {
                    source: Location::local(source),
                    conflict: choice.conflict,
                    target_name: None,
                })
                .collect(),
            move_sources: choice.moving,
            verify: false,
        })
    }

    fn stages(&self) -> io::Result<Vec<PathBuf>> {
        Ok(names(&self.destination)?
            .into_iter()
            .filter(|name| name.starts_with(".strata-copy-"))
            .map(|name| self.destination.join(name))
            .collect())
    }
}

impl Drop for Drives {
    fn drop(&mut self) {
        set_folder_for_test(None);
    }
}

#[derive(Clone, Copy, Debug)]
struct Choice {
    moving: bool,
    conflict: TransferConflict,
}

const COPY: Choice = Choice {
    moving: false,
    conflict: TransferConflict::FailIfExists,
};
const MOVE: Choice = Choice {
    moving: true,
    ..COPY
};

fn interrupted() -> Vec<InterruptedCopy> {
    glib::MainContext::default()
        .block_on(gio::spawn_blocking(super::super::paste::interrupted))
        .expect("the records are read")
}

fn go_on(copy: &InterruptedCopy) -> Vec<OperationEvent> {
    let events = Rc::new(RefCell::new(Vec::new()));
    let emitted = events.clone();
    let _operation = LocalOperationProvider.continue_copy(
        ContinueCopyRequest {
            id: OperationRequestId(5201),
            record: copy.record.clone(),
        },
        Rc::new(move |event| emitted.borrow_mut().push(event)),
    );
    wait_for_operation(&events, ended);
    events.take()
}

fn ended(event: &OperationEvent) -> bool {
    matches!(
        event,
        OperationEvent::Pasted { .. } | OperationEvent::TransferFailed { .. }
    )
}

fn pasted(events: &[OperationEvent]) -> bool {
    matches!(events.last(), Some(OperationEvent::Pasted { .. }))
}

/// The files beneath `root` by their path in it, and folders with no contents.
fn tree(root: &Path) -> io::Result<Tree> {
    let mut tree = Tree::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder)? {
            let path = entry?.path();
            let name = path.strip_prefix(root).map_err(io::Error::other)?;
            if path.is_dir() {
                tree.insert(name.to_path_buf(), Vec::new());
                folders.push(path);
            } else {
                tree.insert(name.to_path_buf(), fs::read(&path)?);
            }
        }
    }
    Ok(tree)
}

/// Leaves out hidden folders and files that were cut off before their names were written down.
/// They are empty, and the cleanup of leftovers offers them.
fn without_unrecorded(mut tree: Tree, recorded: &HashSet<OsString>) -> Tree {
    tree.retain(|path, contents| {
        let name = path.as_os_str();
        let hidden = name.as_encoded_bytes().starts_with(b".strata-copy-");
        !hidden || !contents.is_empty() || recorded.contains(name)
    });
    tree
}

fn assert_nothing_lost(original: &Tree, places: [&Path; 2], case: &str) -> io::Result<()> {
    let [source, copy] = places.map(tree);
    let (source, copy) = (source.unwrap_or_default(), copy.unwrap_or_default());
    for (path, contents) in original {
        assert!(
            source.get(path) == Some(contents) || copy.get(path) == Some(contents),
            "{case}: {path:?} is whole nowhere"
        );
    }
    Ok(())
}

fn on_a_stick(op: Op, after: usize) -> Quirks {
    Quirks {
        unplugged_after: Some((op, "*", after)),
        tmpfile: Support::Rejected(rustix::io::Errno::OPNOTSUPP),
        reflink: Support::Rejected(rustix::io::Errno::OPNOTSUPP),
        own_device: true,
        ..Quirks::vfat()
    }
}

/// Cuts the paste off after `after` calls of `op`, goes on with it, and returns whether it was
/// cut off at all.
fn cut_and_continue(
    (op, after): (Op, usize),
    choice: Choice,
    make: impl Fn(&Drives) -> io::Result<Vec<PathBuf>>,
) -> Result<bool, Box<dyn Error>> {
    let case = format!("{op:?} {after}, {choice:?}");
    let drives = Drives::new()?;
    let items = make(&drives)?;
    let original = tree(&drives.sources)?;
    let destination = FsQuirks::install(&drives.destination, on_a_stick(op, after));

    let cut = !pasted(&drives.paste(&items, choice));

    let places = [drives.sources.as_path(), drives.destination.as_path()];
    assert_nothing_lost(&original, places, &case)?;
    destination.replug();
    for copy in interrupted() {
        let recorded = claimed_stages(&drives.destination);
        let events = go_on(&copy);
        assert!(pasted(&events), "{case}: {events:?}");
        let copied = without_unrecorded(tree(&drives.destination)?, &recorded);
        assert!(copied == original, "{case}: {:?}", copied.keys());
        let left = if choice.moving {
            Tree::new()
        } else {
            original.clone()
        };
        assert_eq!(tree(&drives.sources)?, left, "{case}");
    }
    assert_eq!(interrupted(), [], "{case}");
    Ok(cut)
}

const CUTS: [Op; 8] = [
    Op::Mkdir,
    Op::Create,
    Op::Write,
    Op::CopyRange,
    Op::SetTimes,
    Op::Rename,
    Op::SyncFs,
    Op::Stat,
];
const LONGEST: usize = 60;

fn cut_everywhere(
    choice: Choice,
    make: impl Fn(&Drives) -> io::Result<Vec<PathBuf>>,
) -> Result<(), Box<dyn Error>> {
    let _serial = ASYNC_MAIN_CONTEXT_DEFAULT.lock()?;
    let mut cuts = 0;
    for op in CUTS {
        for after in 0..LONGEST {
            if !cut_and_continue((op, after), choice, &make)? {
                break;
            }
            cuts += 1;
        }
    }
    assert!(cuts > 10, "only {cuts} cuts");
    Ok(())
}

#[test]
fn a_copied_folder_is_completed_wherever_it_was_cut_off() -> Result<(), Box<dyn Error>> {
    cut_everywhere(COPY, |drives| Ok(vec![drives.folder()?]))
}

#[test]
fn a_moved_folder_is_completed_wherever_it_was_cut_off() -> Result<(), Box<dyn Error>> {
    cut_everywhere(MOVE, |drives| Ok(vec![drives.folder()?]))
}

#[test]
fn files_are_completed_wherever_their_move_was_cut_off() -> Result<(), Box<dyn Error>> {
    cut_everywhere(MOVE, |drives| drives.files(6))
}

struct Cut {
    drives: Drives,
    original: Tree,
    copy: InterruptedCopy,
    destination: FsQuirks,
    folder: PathBuf,
}

impl Cut {
    /// Cut off before the last file got its times.
    fn folder(choice: Choice) -> Result<Self, Box<dyn Error>> {
        let drives = Drives::new()?;
        let folder = drives.folder()?;
        let original = tree(&drives.sources)?;
        let destination = FsQuirks::install(&drives.destination, on_a_stick(Op::SetTimes, 2));
        assert!(!pasted(
            &drives.paste(std::slice::from_ref(&folder), choice)
        ));
        destination.replug();
        let copy = interrupted().pop().ok_or("a record")?;
        Ok(Self {
            drives,
            original,
            copy,
            destination,
            folder,
        })
    }
}

#[test]
fn a_file_with_the_right_size_and_date_but_other_bytes_is_copied_again()
-> Result<(), Box<dyn Error>> {
    let _serial = ASYNC_MAIN_CONTEXT_DEFAULT.lock()?;
    for choice in [COPY, MOVE] {
        let cut = Cut::folder(choice)?;
        let stage = cut.drives.stages()?.pop().ok_or("a stage")?;
        let mut spoiled = 0;
        for (name, contents) in tree(&stage)? {
            if !contents.is_empty() {
                let path = stage.join(name);
                let modified = fs::metadata(&path)?.modified()?;
                fs::write(&path, vec![b'x'; contents.len()])?;
                fs::File::options()
                    .write(true)
                    .open(&path)?
                    .set_modified(modified)?;
                spoiled += 1;
            }
        }
        assert!(spoiled > 0);

        assert!(pasted(&go_on(&cut.copy)), "{choice:?}");

        assert_eq!(tree(&cut.drives.destination)?, cut.original, "{choice:?}");
        assert_eq!(cut.folder.exists(), !choice.moving, "{choice:?}");
    }
    Ok(())
}

#[test]
fn a_continued_copy_that_is_cut_off_again_can_go_on_too() -> Result<(), Box<dyn Error>> {
    let _serial = ASYNC_MAIN_CONTEXT_DEFAULT.lock()?;
    for choice in [COPY, MOVE] {
        let cut = Cut::folder(choice)?;
        drop(cut.destination);
        let destination = FsQuirks::install(&cut.drives.destination, on_a_stick(Op::SetTimes, 1));
        assert!(!pasted(&go_on(&cut.copy)), "{choice:?}");
        destination.replug();
        let places = [
            cut.drives.sources.as_path(),
            cut.drives.destination.as_path(),
        ];
        assert_nothing_lost(&cut.original, places, "cut off twice")?;

        let copy = interrupted().pop().ok_or("the record is kept")?;
        assert!(pasted(&go_on(&copy)), "{choice:?}");

        assert_eq!(tree(&cut.drives.destination)?, cut.original, "{choice:?}");
        assert_eq!(interrupted(), []);
    }
    Ok(())
}

#[test]
fn a_name_taken_meanwhile_is_not_overwritten() -> Result<(), Box<dyn Error>> {
    let _serial = ASYNC_MAIN_CONTEXT_DEFAULT.lock()?;
    let cut = Cut::folder(MOVE)?;
    let taken = cut.drives.destination.join("folder");
    fs::create_dir(&taken)?;
    fs::write(taken.join("a"), "someone else's")?;

    assert!(pasted(&go_on(&cut.copy)));

    assert_eq!(fs::read(taken.join("a"))?, b"someone else's");
    assert_eq!(names(&taken)?, ["a"]);
    assert_eq!(names(&cut.drives.destination)?.len(), 2);
    Ok(())
}

/// The source's drive goes away, so the folder gets its name with files missing.
fn without_its_source(choice: Choice) -> Result<Cut, Box<dyn Error>> {
    let drives = Drives::new()?;
    let folder = drives.folder()?;
    let original = tree(&drives.sources)?;
    let destination = FsQuirks::install(
        &drives.destination,
        Quirks {
            own_device: true,
            ..Quirks::ext4()
        },
    );
    let source = FsQuirks::install(
        &drives.sources,
        Quirks {
            unplugged_after: Some((Op::OpenSource, "*", 2)),
            ..Quirks::ext4()
        },
    );
    assert!(!pasted(
        &drives.paste(std::slice::from_ref(&folder), choice)
    ));
    source.replug();
    drop(source);
    let copy = interrupted().pop().ok_or("a record")?;
    Ok(Cut {
        drives,
        original,
        copy,
        destination,
        folder,
    })
}

#[test]
fn a_folder_that_lost_its_source_gets_what_is_missing() -> Result<(), Box<dyn Error>> {
    let _serial = ASYNC_MAIN_CONTEXT_DEFAULT.lock()?;
    for choice in [COPY, MOVE] {
        let cut = without_its_source(choice)?;

        assert!(pasted(&go_on(&cut.copy)), "{choice:?}");

        assert_eq!(tree(&cut.drives.destination)?, cut.original, "{choice:?}");
        assert_eq!(cut.folder.exists(), !choice.moving, "{choice:?}");
    }
    Ok(())
}

#[test]
fn a_folder_whose_source_is_gone_for_good_is_not_called_finished() -> Result<(), Box<dyn Error>> {
    let _serial = ASYNC_MAIN_CONTEXT_DEFAULT.lock()?;
    let cut = without_its_source(COPY)?;
    let copied = tree(&cut.drives.destination)?;
    fs::remove_dir_all(&cut.folder)?;

    let events = go_on(&cut.copy);

    assert_eq!(followed_report(&events).not_copied(), 1, "{events:?}");
    assert_eq!(tree(&cut.drives.destination)?, copied);
    assert_eq!(interrupted(), []);
    Ok(())
}

/// A copied file, and its path in the copied folder.
fn copied_file(cut: &Cut) -> Result<(PathBuf, Vec<u8>), Box<dyn Error>> {
    tree(&cut.drives.destination)?
        .into_iter()
        .find(|(_, contents)| !contents.is_empty())
        .ok_or_else(|| "a copied file".into())
}

#[test]
fn a_copy_the_user_changed_is_left_alone_and_its_original_too() -> Result<(), Box<dyn Error>> {
    let _serial = ASYNC_MAIN_CONTEXT_DEFAULT.lock()?;
    for choice in [COPY, MOVE] {
        let cut = without_its_source(choice)?;
        let (path, _) = copied_file(&cut)?;
        fs::write(cut.drives.destination.join(&path), "my own words")?;

        let events = go_on(&cut.copy);

        assert_eq!(
            fs::read(cut.drives.destination.join(&path))?,
            b"my own words"
        );
        assert_eq!(
            tree(&cut.drives.sources)?.get(&path),
            cut.original.get(&path),
            "{choice:?}"
        );
        assert_eq!(followed_report(&events).not_copied(), 1, "{events:?}");
        assert_eq!(interrupted(), []);
    }
    Ok(())
}

#[test]
fn a_file_the_drive_never_got_to_the_end_of_is_completed() -> Result<(), Box<dyn Error>> {
    let _serial = ASYNC_MAIN_CONTEXT_DEFAULT.lock()?;
    for choice in [COPY, MOVE] {
        let cut = without_its_source(choice)?;
        let (path, contents) = copied_file(&cut)?;
        let mut torn = contents[..1024].to_vec();
        torn.resize(contents.len(), 0);
        fs::write(cut.drives.destination.join(&path), torn)?;

        assert!(pasted(&go_on(&cut.copy)), "{choice:?}");

        assert_eq!(tree(&cut.drives.destination)?, cut.original, "{choice:?}");
    }
    Ok(())
}

#[test]
fn discard_removes_the_unfinished_copy_and_nothing_else() -> Result<(), Box<dyn Error>> {
    let _serial = ASYNC_MAIN_CONTEXT_DEFAULT.lock()?;
    let cut = Cut::folder(MOVE)?;
    fs::write(cut.drives.destination.join("mine"), "mine")?;
    let discarded = Rc::new(RefCell::new(None));
    let answer = discarded.clone();

    LocalOperationProvider.discard_copy(
        cut.copy.record.clone(),
        Box::new(move |result| drop(answer.replace(Some(result)))),
    );
    while discarded.borrow().is_none() {
        glib::MainContext::default().iteration(true);
    }

    assert_eq!(discarded.take(), Some(Ok(())));
    assert_eq!(names(&cut.drives.destination)?, ["mine"]);
    assert_eq!(tree(&cut.drives.sources)?, cut.original);
    assert_eq!(interrupted(), []);
    Ok(())
}

#[test]
fn a_finished_copy_and_an_ordinary_failure_leave_no_record() -> Result<(), Box<dyn Error>> {
    let _serial = ASYNC_MAIN_CONTEXT_DEFAULT.lock()?;
    let drives = Drives::new()?;
    let folder = drives.folder()?;
    assert!(pasted(&drives.paste(std::slice::from_ref(&folder), COPY)));
    assert_eq!(interrupted(), []);

    let full = Quirks {
        fail: vec![(Op::Mkdir, "*", 0, rustix::io::Errno::NOSPC)],
        ..Quirks::ext4()
    };
    let _destination = FsQuirks::install(&drives.destination, full);
    fs::rename(&folder, drives.sources.join("other"))?;
    assert!(!pasted(
        &drives.paste(&[drives.sources.join("other")], COPY)
    ));
    assert_eq!(interrupted(), []);
    assert!(drives.root.path().join("records").is_dir());
    Ok(())
}
