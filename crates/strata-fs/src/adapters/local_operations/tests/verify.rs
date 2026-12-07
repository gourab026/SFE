// SPDX-License-Identifier: MIT

use std::os::unix::fs::FileExt;

use rustix::io::Errno;

use super::fs_quirks::{Op, Racer, Support};
use super::*;

const SOURCE: &str = "source.bin";
const ORIGINAL: &[u8] = b"the file this paste replaces";

#[derive(Clone, Copy, Debug)]
enum Route {
    NewCopy,
    Replace,
    MoveToAnotherDevice,
}

struct Paste {
    _root: tempfile::TempDir,
    sources: PathBuf,
    destination: PathBuf,
    contents: Vec<u8>,
    events: Vec<OperationEvent>,
}

impl Paste {
    fn run(
        route: Route,
        contents: Vec<u8>,
        verify: bool,
        corrupt: bool,
    ) -> Result<Self, Box<dyn Error>> {
        let root = tempfile::tempdir()?;
        let sources = root.path().join("sources");
        let destination = root.path().join("destination");
        fs::create_dir(&sources)?;
        fs::create_dir(&destination)?;
        fs::write(sources.join(SOURCE), &contents)?;
        let conflict = if matches!(route, Route::Replace) {
            fs::write(destination.join(SOURCE), ORIGINAL)?;
            TransferConflict::ReplaceExisting
        } else {
            TransferConflict::FailIfExists
        };
        let after = if corrupt {
            [Op::CopyRange, Op::Write]
                .map(|op| (op, "*", 0, flip_first_staged_byte(&destination)))
                .into()
        } else {
            Vec::new()
        };
        let _destination = FsQuirks::install(
            &destination,
            Quirks {
                tmpfile: Support::Rejected(Errno::OPNOTSUPP),
                reflink: Support::Rejected(Errno::OPNOTSUPP),
                own_device: matches!(route, Route::MoveToAnotherDevice),
                after,
                ..Quirks::default()
            },
        );
        let events = paste_events(PasteRequest {
            id: OperationRequestId(4_242),
            destination: Location::local(&destination),
            items: vec![PasteItem {
                source: Location::local(sources.join(SOURCE)),
                conflict,
                target_name: None,
            }],
            move_sources: matches!(route, Route::MoveToAnotherDevice),
            verify,
        });
        Ok(Self {
            _root: root,
            sources,
            destination,
            contents,
            events,
        })
    }

    fn failure(&self) -> Option<&str> {
        self.events.iter().find_map(|event| match event {
            OperationEvent::TransferFailed { message, .. } => Some(message.as_str()),
            _ => None,
        })
    }

    fn landed(&self) -> Option<Vec<u8>> {
        fs::read(self.destination.join(SOURCE)).ok()
    }
}

/// Flips the first byte of the copy being written, once its data starts landing.
fn flip_first_staged_byte(folder: &Path) -> Racer {
    let folder = folder.to_path_buf();
    Box::new(move || {
        let staged = fs::read_dir(&folder)
            .into_iter()
            .flatten()
            .flatten()
            .find(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with(".strata-copy-")
            });
        if let Some(staged) = staged
            && let Ok(file) = fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(staged.path())
        {
            let mut first = [0];
            if matches!(file.read_at(&mut first, 0), Ok(1)) {
                drop(file.write_at(&[!first[0]], 0));
            }
        }
    })
}

fn mismatch() -> String {
    rust_i18n::t!(
        "The copy of %{name} did not match the original",
        name = SOURCE
    )
    .into_owned()
}

#[test]
fn a_verified_copy_that_does_not_match_fails_and_keeps_what_was_there() -> Result<(), Box<dyn Error>>
{
    let _serial = serial()?;
    for route in [Route::NewCopy, Route::Replace, Route::MoveToAnotherDevice] {
        let paste = Paste::run(route, patterned(3 * 1024 * 1024), true, true)?;

        let failure = paste.failure().unwrap_or_default();
        assert!(failure.contains(&mismatch()), "{route:?}: {failure:?}");
        let kept = match route {
            Route::Replace => Some(ORIGINAL.to_vec()),
            Route::NewCopy | Route::MoveToAnotherDevice => None,
        };
        assert_eq!(paste.landed(), kept, "{route:?}: the destination");
        assert_eq!(
            fs::read(paste.sources.join(SOURCE))?,
            paste.contents,
            "{route:?}: the source"
        );
        assert_eq!(
            names(&paste.destination)?,
            kept.map_or_else(Vec::new, |_| vec![SOURCE.to_owned()]),
            "{route:?}: no stage is left"
        );
    }
    Ok(())
}

#[test]
fn copies_are_checked_only_when_asked() -> Result<(), Box<dyn Error>> {
    let _serial = serial()?;
    for (contents, verify, corrupt, whole) in [
        (patterned(3 * 1024 * 1024), true, false, true),
        (Vec::new(), true, false, true),
        (patterned(3 * 1024 * 1024), false, true, false),
    ] {
        let case = format!(
            "{} bytes, verify {verify}, corrupt {corrupt}",
            contents.len()
        );
        let paste = Paste::run(Route::NewCopy, contents, verify, corrupt)?;

        assert_eq!(paste.failure(), None, "{case}");
        assert_eq!(
            paste.landed() == Some(paste.contents.clone()),
            whole,
            "{case}"
        );
    }
    Ok(())
}

fn patterned(length: usize) -> Vec<u8> {
    (0..length).map(|index| (index % 251) as u8).collect()
}

fn names(folder: &Path) -> Result<Vec<String>, Box<dyn Error>> {
    let mut names = fs::read_dir(folder)?
        .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
        .collect::<Result<Vec<_>, std::io::Error>>()?;
    names.sort();
    Ok(names)
}
