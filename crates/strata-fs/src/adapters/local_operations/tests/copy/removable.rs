// SPDX-License-Identifier: MIT

use super::*;

const MIB: usize = 1 << 20;

struct Drive {
    _root: tempfile::TempDir,
    sources: Vec<PathBuf>,
    destination: PathBuf,
    scope: FsQuirks,
}

fn drive(files: &[usize], quirks: Quirks) -> Result<Drive, Box<dyn Error>> {
    let root = tempfile::tempdir()?;
    let destination = root.path().join("destination");
    fs::create_dir(&destination)?;
    let sources = files
        .iter()
        .enumerate()
        .map(|(index, size)| {
            let source = root.path().join(format!("{index}.bin"));
            fs::write(&source, vec![7; *size]).map(|()| source)
        })
        .collect::<io::Result<Vec<_>>>()?;
    Ok(Drive {
        scope: FsQuirks::install(&destination, quirks),
        _root: root,
        sources,
        destination,
    })
}

impl Drive {
    /// Flushes that ended before the copy wrote its last bytes.
    fn stored_on_the_way(&self) -> usize {
        let calls = self.scope.calls();
        let last = calls.iter().rposition(|call| call.op == Op::Write);
        calls[..last.unwrap_or_default()]
            .iter()
            .filter(|call| call.op == Op::SyncFs)
            .count()
    }
}

#[test]
fn a_removable_drive_stores_a_copy_as_it_goes() -> Result<(), Box<dyn Error>> {
    let _serial = serial()?;
    for (case, files, removable) in [
        ("one large file", vec![24 * MIB], true),
        ("many files one at a time", vec![2 * MIB; 6], true),
        ("many files in parallel", vec![MIB; 24], true),
        ("an internal disk", vec![24 * MIB], false),
    ] {
        let drive = drive(
            &files,
            Quirks {
                removable,
                ..Quirks::vfat()
            },
        )?;

        paste_into(&drive.destination, &drive.sources);

        let stored = drive.stored_on_the_way();
        assert_eq!(stored > 0, removable, "{case}: {stored}");
        for (index, size) in files.iter().enumerate() {
            let copied = fs::metadata(drive.destination.join(format!("{index}.bin")))?;
            assert_eq!(copied.len(), *size as u64, "{case}");
        }
    }
    Ok(())
}

#[test]
fn a_removable_drive_that_fails_to_store_ends_the_copy_at_once() -> Result<(), Box<dyn Error>> {
    let _serial = serial()?;
    let drive = drive(
        &[64 * MIB],
        Quirks {
            removable: true,
            fail: vec![(Op::SyncFs, "*", 0, Errno::IO)],
            ..Quirks::vfat()
        },
    )?;

    let events = paste_events(PasteRequest {
        id: OperationRequestId(1591),
        destination: Location::local(&drive.destination),
        items: vec![PasteItem {
            source: Location::local(&drive.sources[0]),
            conflict: TransferConflict::FailIfExists,
            target_name: None,
        }],
        move_sources: false,
        verify: false,
    });

    assert!(matches!(
        events.last(),
        Some(OperationEvent::TransferFailed { .. })
    ));
    assert!(drive.scope.count(Op::Write) < 64);
    assert!(names(&drive.destination)?.is_empty());
    Ok(())
}
