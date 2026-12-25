// SPDX-License-Identifier: MIT

//! Pastes with an item that cannot be copied, or more than the destination holds.

use rustix::io::Errno;

use super::fs_quirks::{Op, Support};
use super::*;
use crate::services::{KeptCause, SpaceShort, TransferReport};

const CONFLICTS: [TransferConflict; 2] = [TransferConflict::FailIfExists, TransferConflict::Merge];

struct Drives {
    root: tempfile::TempDir,
    sources: PathBuf,
    destination: PathBuf,
}

impl Drives {
    fn new() -> io::Result<Self> {
        let root = tempfile::tempdir()?;
        let sources = root.path().join("sources");
        let destination = root.path().join("destination");
        fs::create_dir(&sources)?;
        fs::create_dir(&destination)?;
        Ok(Self {
            root,
            sources,
            destination,
        })
    }

    /// `folder` with files `a`, `b` and `c`, and at the destination too for a merge.
    fn folder(&self, conflict: TransferConflict) -> io::Result<PathBuf> {
        let folder = self.sources.join("folder");
        fs::create_dir(&folder)?;
        for name in ["a", "b", "c"] {
            fs::write(folder.join(name), name)?;
        }
        if conflict == TransferConflict::Merge {
            fs::create_dir(self.destination.join("folder"))?;
        }
        Ok(folder)
    }

    fn paste(
        &self,
        items: &[&Path],
        conflict: TransferConflict,
        move_sources: bool,
    ) -> PasteRequest {
        PasteRequest {
            id: OperationRequestId(4100),
            destination: Location::local(&self.destination),
            items: items
                .iter()
                .map(|source| PasteItem {
                    source: Location::local(source),
                    conflict,
                    target_name: None,
                })
                .collect(),
            move_sources,
            verify: false,
        }
    }
}

fn failing(op: Op, name: &'static str, error: Errno) -> Quirks {
    Quirks {
        fail: vec![(op, name, 0, error)],
        ..Quirks::ext4()
    }
}

fn reasons(report: &TransferReport) -> Vec<String> {
    let kept = report.kept.iter().filter_map(|item| match &item.cause {
        KeptCause::NotCopied(reason) => Some(reason.clone()),
        _ => None,
    });
    let failed = report.failed.iter().map(|item| item.reason.clone());
    failed.chain(kept).collect()
}

#[test]
fn a_folder_is_copied_without_the_file_that_cannot_be_read() -> Result<(), Box<dyn Error>> {
    let _serial = ASYNC_MAIN_CONTEXT_DEFAULT.lock()?;
    for moving in [false, true] {
        for conflict in CONFLICTS {
            let case = format!("{conflict:?}, moving {moving}");
            let drives = Drives::new()?;
            let folder = drives.folder(conflict)?;
            let _source =
                FsQuirks::install(&drives.sources, failing(Op::OpenSource, "b", Errno::IO));
            let _destination = FsQuirks::install(&drives.destination, Quirks::vfat());

            let events = run_paste(drives.paste(&[&folder], conflict, moving));

            let report = followed_report(&events);
            assert_eq!(report.not_copied(), 1, "{case}: {events:?}");
            assert!(reasons(&report)[0].contains('b'), "{case}: {report:?}");
            assert_eq!(
                names(&drives.destination.join("folder"))?,
                ["a", "c"],
                "{case}"
            );
            let left: &[&str] = if moving { &["b"] } else { &["a", "b", "c"] };
            assert_eq!(names(&folder)?, left, "{case}");
        }
    }
    Ok(())
}

/// A FAT drive that takes one file at a time.
fn slow_stick() -> Quirks {
    Quirks {
        tmpfile: Support::Rejected(Errno::OPNOTSUPP),
        rotational: Some(true),
        ..Quirks::vfat()
    }
}

fn three_files(drives: &Drives) -> io::Result<[PathBuf; 3]> {
    let items = ["1", "2", "3"].map(|name| drives.sources.join(name));
    for item in &items {
        fs::write(item, "contents")?;
    }
    Ok(items)
}

#[test]
fn a_full_drive_keeps_what_was_copied_and_says_what_is_missing() -> Result<(), Box<dyn Error>> {
    let _serial = ASYNC_MAIN_CONTEXT_DEFAULT.lock()?;
    for moving in [false, true] {
        let drives = Drives::new()?;
        let items = three_files(&drives)?;
        let _source = FsQuirks::install(&drives.sources, Quirks::ext4());
        let _destination = FsQuirks::install(
            &drives.destination,
            Quirks {
                fail: vec![(Op::Create, ".strata-copy-*", 1, Errno::NOSPC)],
                ..slow_stick()
            },
        );
        let paths = items.each_ref().map(PathBuf::as_path);

        let events = paste_events(drives.paste(&paths, TransferConflict::FailIfExists, moving));

        assert_eq!(names(&drives.destination)?, ["1"], "moving {moving}");
        assert_eq!(fs::read(drives.destination.join("1"))?, b"contents");
        assert_eq!(
            items.each_ref().map(|item| item.exists()),
            [!moving, true, true],
            "moving {moving}"
        );
        assert!(
            matches!(
                terminal_transfer(&events),
                Some(OperationEvent::TransferFailed { .. })
            ),
            "moving {moving}: {events:?}"
        );
        assert_eq!(
            followed_report(&events).not_copied(),
            2,
            "moving {moving}: {events:?}"
        );
    }
    Ok(())
}

#[test]
fn a_drive_that_is_gone_ends_the_transfer_at_once() -> Result<(), Box<dyn Error>> {
    let _serial = ASYNC_MAIN_CONTEXT_DEFAULT.lock()?;
    for moving in [false, true] {
        let drives = Drives::new()?;
        let items = three_files(&drives)?;
        let _source = FsQuirks::install(&drives.sources, Quirks::ext4());
        let destination = FsQuirks::install(
            &drives.destination,
            Quirks {
                unplugged_after: Some((Op::Create, ".strata-copy-*", 1)),
                ..slow_stick()
            },
        );
        let paths = items.each_ref().map(PathBuf::as_path);

        let events = paste_events(drives.paste(&paths, TransferConflict::FailIfExists, moving));

        assert!(
            matches!(
                terminal_transfer(&events),
                Some(OperationEvent::TransferFailed { .. })
            ),
            "moving {moving}: {events:?}"
        );
        assert_eq!(
            destination.count(Op::Create),
            2,
            "moving {moving}: the third file is not tried"
        );
        for item in &items[1..] {
            assert!(item.exists(), "moving {moving}: {item:?}");
        }
        assert!(
            items[0].exists() || drives.destination.join("1").exists(),
            "moving {moving}"
        );
    }
    Ok(())
}

#[test]
fn an_item_that_cannot_be_copied_does_not_keep_the_others() -> Result<(), Box<dyn Error>> {
    let _serial = ASYNC_MAIN_CONTEXT_DEFAULT.lock()?;
    for moving in [false, true] {
        let drives = Drives::new()?;
        let items = three_files(&drives)?;
        let _source =
            FsQuirks::install(&drives.sources, failing(Op::OpenSource, "2", Errno::ACCESS));
        let _destination = FsQuirks::install(&drives.destination, Quirks::ext4());
        let items = items.each_ref().map(PathBuf::as_path);

        let events = run_paste(drives.paste(&items, TransferConflict::FailIfExists, moving));

        assert_eq!(names(&drives.destination)?, ["1", "3"], "moving {moving}");
        assert_eq!(followed_report(&events).not_copied(), 1, "{events:?}");
        assert!(items[1].exists());
        assert_eq!(items[0].exists(), !moving);
    }
    Ok(())
}

fn paste_short(
    request: PasteRequest,
    answer: impl Fn(SpaceShort) + 'static,
) -> Vec<OperationEvent> {
    let events = Rc::new(RefCell::new(Vec::new()));
    let emitted = events.clone();
    let _operation = LocalOperationProvider.paste(
        request,
        Rc::new(move |event| {
            if let OperationEvent::SpaceShort { short, .. } = &event {
                answer(short.clone());
            }
            emitted.borrow_mut().push(event);
        }),
    );
    wait_for_operation(&events, |event| {
        matches!(
            event,
            OperationEvent::Pasted { .. }
                | OperationEvent::TransferFailed { .. }
                | OperationEvent::Cancelled { .. }
        )
    });
    events.take()
}

#[test]
fn a_paste_that_will_not_fit_asks_before_it_writes() -> Result<(), Box<dyn Error>> {
    let _serial = ASYNC_MAIN_CONTEXT_DEFAULT.lock()?;
    for (free, answer, asked, copied) in [
        (4, true, true, true),
        (4, false, true, false),
        (1 << 20, false, false, true),
    ] {
        let case = format!("{free} free, answered {answer}");
        let drives = Drives::new()?;
        let source = drives.sources.join("film.bin");
        fs::write(&source, b"contents")?;
        let _source = FsQuirks::install(&drives.sources, Quirks::ext4());
        let _destination = FsQuirks::install(
            &drives.destination,
            Quirks {
                free_bytes: Some(free),
                ..Quirks::vfat()
            },
        );
        let there = drives.destination.clone();

        let events = paste_short(
            drives.paste(&[&source], TransferConflict::FailIfExists, false),
            move |short| {
                assert_eq!((short.needed, short.free, short.moving), (8, 4, false));
                assert!(names(&there).expect("destination").is_empty());
                short.decision.answer(answer);
            },
        );

        assert_eq!(
            events
                .iter()
                .any(|event| matches!(event, OperationEvent::SpaceShort { .. })),
            asked,
            "{case}: {events:?}"
        );
        assert_eq!(
            drives.destination.join("film.bin").exists(),
            copied,
            "{case}"
        );
        assert_eq!(names(&drives.destination)?.len(), usize::from(copied));
        assert!(source.exists() && drives.root.path().exists());
    }
    Ok(())
}
