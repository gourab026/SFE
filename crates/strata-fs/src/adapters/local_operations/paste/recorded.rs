// SPDX-License-Identifier: MIT

//! Pastes that are written down as they go, and going on with one that was cut off.

use super::super::journal::{self, Header, Journal, Progress, RecordedItem, Run};
use super::*;
use crate::adapters::volume::MountKey;
use crate::services::{ContinueCopyRequest, InterruptedCopy, ShownName};

/// The record a paste keeps, and what earlier runs left of its items.
pub(in crate::adapters::local_operations) struct PasteRecord {
    journal: Arc<Journal>,
    header: Header,
    /// In the order of the paste's items.
    places: Vec<Place>,
    trusted_since: Option<i64>,
    continued: bool,
    /// Hidden folders of earlier runs, each with the name its item has now.
    to_clear: RefCell<Vec<(OsString, OsString)>>,
}

#[derive(Clone, Default)]
struct Place {
    /// Which of the record's items it is.
    item: usize,
    stages: Arc<[OsString]>,
    fill: Option<Fill>,
}

/// An item that already has its name is compared with its source, and completed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Fill {
    Only,
    /// Nothing tells whether an earlier run made it, so a different one is copied beside it.
    OrNumber,
}

/// What a paste goes on with.
pub(super) struct Continuing {
    journal: Journal,
    header: Header,
    places: HashMap<Location, Place>,
    trusted_since: Option<i64>,
    to_clear: Vec<(OsString, OsString)>,
    missing: Vec<Location>,
    /// Bytes at the destination that won't be written again.
    pub(super) already: u64,
}

pub(super) enum Ending {
    Finished,
    Cancelled,
    /// A drive went away, or what was written may not have reached it.
    CutOff,
    Failed,
}

enum Step {
    Done(OsString),
    /// What was copied of it stays.
    Partial(OsString),
    Missing,
    Again(TransferConflict, OsString, Option<Fill>),
}

fn is_there(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

/// Which mount a run writes to. One that cannot be told from a later mount matches none.
fn current_run(destination: &Path) -> Option<Run> {
    let folder = open_local_parent_directory(destination).ok()?;
    let boot = std::fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?;
    let mount = match fs_ops::fs().mount_key(std::os::fd::AsFd::as_fd(&folder)) {
        MountKey::Unique(id) => format!("{}:{id}", boot.trim()),
        _ => glib::uuid_string_random().to_string(),
    };
    let since = copy_engine::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    Some(Run {
        mount,
        since: i64::try_from(since).ok()?,
    })
}

/// Bytes of the files at `path`, whichever of them turn out to be whole.
fn bytes_at(path: &Path) -> u64 {
    let Ok(stat) = path.symlink_metadata() else {
        return 0;
    };
    if !stat.is_dir() {
        return stat.len();
    }
    std::fs::read_dir(path)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| bytes_at(&entry.path()))
        .fold(0, u64::saturating_add)
}

impl Continuing {
    fn open(request: &ContinueCopyRequest) -> Option<(PasteRequest, Self)> {
        let record = journal::open_listed(&request.record)?;
        if !record.header.drives_present() {
            return None;
        }
        let run = current_run(&record.header.destination)?;
        let trusted_since = record.same_mount_since(&run);
        record.journal.run_again(&run);
        let mut continuing = Self {
            header: record.header,
            journal: record.journal,
            places: HashMap::new(),
            trusted_since,
            to_clear: Vec::new(),
            missing: Vec::new(),
            already: 0,
        };
        let items = record
            .items
            .into_iter()
            .enumerate()
            .filter_map(|(index, progress)| continuing.add(index, progress))
            .collect();
        let paste = PasteRequest {
            id: request.id,
            destination: Location::local(continuing.header.destination.clone()),
            items,
            move_sources: continuing.header.moving,
            verify: continuing.header.verify,
        };
        Some((paste, continuing))
    }

    fn clear(&mut self, stages: Vec<OsString>, name: &OsStr) {
        let stages = stages.into_iter();
        self.to_clear
            .extend(stages.map(|stage| (stage, name.to_owned())));
    }

    fn add(&mut self, index: usize, progress: Progress) -> Option<PasteItem> {
        let item = &self.header.items[index];
        let source = Location::local(item.source.clone());
        match next_step(&self.header, item, &progress, self.trusted_since.is_some()) {
            Step::Done(name) => {
                self.clear(progress.stages, &name);
                None
            }
            Step::Partial(name) => {
                self.clear(progress.stages, &name);
                self.missing.push(source);
                None
            }
            Step::Missing => {
                self.missing.push(source);
                None
            }
            Step::Again(conflict, name, fill) => {
                let destination = &self.header.destination;
                let filled = fill.map(|_| name.clone());
                self.already = progress
                    .stages
                    .iter()
                    .chain(&filled)
                    .map(|name| bytes_at(&destination.join(name)))
                    .fold(self.already, u64::saturating_add);
                let place = Place {
                    item: index,
                    stages: progress.stages.into(),
                    fill,
                };
                self.places.insert(source.clone(), place);
                Some(PasteItem {
                    source,
                    conflict,
                    target_name: Some(ShownName { name, cause: None }),
                })
            }
        }
    }
}

fn next_step(header: &Header, item: &RecordedItem, progress: &Progress, trusted: bool) -> Step {
    let placed = progress.published.as_ref();
    let name = placed.map_or_else(
        || item.name.clone().into_os_string(),
        |placed| placed.name.clone(),
    );
    let source_there = is_there(&item.source);
    match placed {
        Some(placed) if !source_there && !placed.whole => return Step::Partial(name),
        Some(placed) if !source_there || (placed.whole && trusted && !header.moving) => {
            return Step::Done(name);
        }
        None if !source_there => return Step::Missing,
        _ => {}
    }
    if !is_there(&header.destination.join(&name)) {
        let conflict = match item.conflict {
            TransferConflict::KeepBoth => TransferConflict::KeepBoth,
            _ => TransferConflict::FailIfExists,
        };
        return Step::Again(conflict, name, None);
    }
    let stage_there = |stage: &OsString| is_there(&header.destination.join(stage));
    // A stage that is gone got the item's name.
    let stage_was_placed = !progress.stages.is_empty() && !progress.stages.iter().any(stage_there);
    let fill = match item.conflict {
        _ if placed.is_some() => Some(Fill::Only),
        TransferConflict::Merge => progress.started.then_some(Fill::Only),
        TransferConflict::FailIfExists if item.source.is_dir() && !item.source.is_symlink() => {
            stage_was_placed.then_some(Fill::Only)
        }
        TransferConflict::FailIfExists => Some(Fill::OrNumber),
        TransferConflict::ReplaceExisting | TransferConflict::KeepBoth => None,
    };
    let conflict = match (fill, item.conflict) {
        (Some(_), _) => TransferConflict::Merge,
        (None, TransferConflict::FailIfExists) => TransferConflict::KeepBoth,
        (None, conflict) => conflict,
    };
    Step::Again(conflict, name, fill)
}

/// What decides whether a paste is worth writing down.
pub(super) struct Recordable<'a> {
    pub(super) request: &'a PasteRequest,
    pub(super) destination: &'a gio::File,
    pub(super) planned: &'a [Option<Planned>],
    pub(super) duplicate: &'a [bool],
    pub(super) sizes: &'a TransferSizes,
}

impl Recordable<'_> {
    fn items(&self) -> Option<Vec<RecordedItem>> {
        let files = self.sizes.total_files.unwrap_or_default();
        let sources = self.request.items.iter().map(|item| &item.source);
        let repeated = sources.clone().collect::<HashSet<_>>().len() < sources.count();
        if repeated
            || self.duplicate.contains(&true)
            || !journal::worth_recording(self.sizes.total, files)
        {
            return None;
        }
        self.request
            .items
            .iter()
            .zip(self.planned)
            .map(|(item, planned)| {
                Some(RecordedItem {
                    source: item.source.native_path()?.to_path_buf(),
                    name: planned.as_ref()?.target.clone().into(),
                    conflict: item.conflict,
                })
            })
            .collect()
    }
}

fn device(path: &Path) -> Option<u64> {
    let (parent, name) = (path.parent()?, path.file_name()?);
    let parent = open_local_parent_directory(parent).ok()?;
    let stat = fs_ops::fs().stat(Entry::new(&parent, name), false).ok()?;
    Some(stat.identity.device)
}

fn device_of_folder(folder: &Path) -> Option<u64> {
    let folder = open_local_parent_directory(folder).ok()?;
    let stat = fs_ops::fs().stat_fd(std::os::fd::AsFd::as_fd(&folder));
    Some(stat.ok()?.identity.device)
}

/// A move within one filesystem copies nothing.
fn copies_data(moving: bool, destination: &Path, items: &[RecordedItem]) -> bool {
    let into = device_of_folder(destination);
    !moving || items.iter().any(|item| device(&item.source) != into)
}

fn stages_folders(destination: &Path) -> bool {
    open_local_parent_directory(destination).is_ok_and(|folder| {
        placement::stages_folders(fs_ops::fs(), std::os::fd::AsFd::as_fd(&folder))
    })
}

impl PasteRecord {
    pub(super) async fn begin(paste: Recordable<'_>) -> Option<Self> {
        let destination = native_path(paste.destination)?;
        let items = paste.items()?;
        let count = items.len();
        let choices = (paste.request.move_sources, paste.request.verify);
        let begun = gio::spawn_blocking(move || {
            if !copies_data(choices.0, &destination, &items) || !stages_folders(&destination) {
                return None;
            }
            let run = current_run(&destination)?;
            let header = Header::new(choices, destination, items)?;
            Some((Journal::begin(&header, &run)?, header))
        })
        .await;
        let (journal, header) = begun.ok().flatten()?;
        let place = |item| Place {
            item,
            ..Place::default()
        };
        Some(Self {
            journal,
            header,
            places: (0..count).map(place).collect(),
            trusted_since: None,
            continued: false,
            to_clear: RefCell::default(),
        })
    }

    pub(super) fn go_on(continuing: Continuing, request: &PasteRequest) -> Self {
        let mut places = continuing.places;
        Self {
            journal: Arc::new(continuing.journal),
            header: continuing.header,
            places: request
                .items
                .iter()
                .map(|item| places.remove(&item.source).unwrap_or_default())
                .collect(),
            trusted_since: continuing.trusted_since,
            continued: true,
            to_clear: RefCell::new(continuing.to_clear),
        }
    }

    pub(super) fn journal(&self) -> Arc<Journal> {
        self.journal.clone()
    }

    pub(super) fn is_continued(&self) -> bool {
        self.continued
    }

    pub(super) fn fill(&self, index: usize) -> Option<Fill> {
        self.places[index].fill
    }

    pub(super) fn of_item(&self, index: usize) -> copy_engine::ItemRecord {
        let place = &self.places[index];
        copy_engine::ItemRecord {
            journal: self.journal.clone(),
            item: place.item,
            stages: place.stages.clone(),
            trusted_since: self.trusted_since,
            continued: self.continued,
        }
    }

    pub(super) async fn note_started(&self, index: usize) {
        let (journal, item) = (self.journal.clone(), self.places[index].item);
        let _ = gio::spawn_blocking(move || journal.started(item)).await;
    }

    pub(in crate::adapters::local_operations) async fn note_published(
        &self,
        index: usize,
        target: &gio::File,
        whole: bool,
    ) {
        let Some(name) = transfer_source_name(target) else {
            return;
        };
        let place = &self.places[index];
        let stages = place.stages.iter().cloned();
        self.to_clear
            .borrow_mut()
            .extend(stages.map(|stage| (stage, name.clone())));
        let (journal, item) = (self.journal.clone(), place.item);
        let placed = journal::Placed { name, whole };
        let _ = gio::spawn_blocking(move || journal.published(item, placed)).await;
    }

    /// Keeps the record only where there is something to go on with.
    pub(super) async fn close(&self, ending: Ending) {
        let (journal, header) = (self.journal.clone(), self.header.clone());
        let to_clear = self.to_clear.take();
        let continued = self.continued;
        let _ = gio::spawn_blocking(move || {
            let keeps = match ending {
                Ending::Finished => false,
                Ending::Cancelled => continued,
                Ending::CutOff => true,
                Ending::Failed => !header.drives_present(),
            };
            if keeps {
                return;
            }
            if matches!(ending, Ending::Finished) {
                for (stage, name) in to_clear {
                    copy_engine::clear_stage(&header.destination, &stage, &name);
                }
            }
            journal.remove();
        })
        .await;
    }
}

/// Whether a drive went away, as it may come back.
pub(super) fn side_is_gone(error: &glib::Error) -> bool {
    ends_transfer(error)
        && !matches!(
            error.kind::<gio::IOErrorEnum>(),
            Some(gio::IOErrorEnum::NoSpace | gio::IOErrorEnum::TooManyOpenFiles)
        )
}

impl Plan {
    pub(super) fn copying_of(&self, index: usize) -> Copying {
        Copying {
            record: self.record.as_ref().map(|record| record.of_item(index)),
            ..self.copying.clone()
        }
    }

    pub(super) fn is_continued(&self) -> bool {
        self.record.as_ref().is_some_and(PasteRecord::is_continued)
    }

    pub(super) fn note_failure(&self, error: &glib::Error) {
        if side_is_gone(error) {
            self.cut_off.set(true);
        }
    }

    pub(super) async fn close_record(&self, ending: Ending) {
        if let Some(record) = &self.record {
            record.close(ending).await;
        }
    }

    pub(super) fn ending(&self, failure: Option<&String>) -> Ending {
        let stopped = self.progress.stopped();
        if self.cut_off.get() || stopped.as_ref().is_some_and(side_is_gone) {
            return Ending::CutOff;
        }
        match failure {
            Some(_) => Ending::Failed,
            None => Ending::Cancelled,
        }
    }

    pub(super) fn report_missing(&self, missing: &[Location]) {
        self.progress.report(missing_report(
            missing,
            &self.destination,
            self.request.move_sources,
        ));
    }
}

/// Items an earlier run did not get to the end of, and that are gone now.
fn missing_report(missing: &[Location], destination: &gio::File, moving: bool) -> TransferReport {
    let mut report = TransferReport::default();
    for source in missing {
        let reason = rust_i18n::t!(
            "“%{name}” is no longer where it was copied from",
            name = source.display_name()
        );
        report.extend(not_copied(source, destination, reason.into_owned(), moving));
    }
    report
}

pub(in crate::adapters::local_operations) fn continue_paste(
    request: ContinueCopyRequest,
    emit: Rc<dyn Fn(OperationEvent)>,
) -> LoadHandle {
    let cancellable = gio::Cancellable::new();
    let gate = PauseGate::default();
    let pausing = (cancellable.clone(), gate.clone());
    let _task = glib::MainContext::default().spawn_local(async move {
        let id = request.id;
        let opened = gio::spawn_blocking(move || Continuing::open(&request)).await;
        let Some((paste, mut continuing)) = opened.ok().flatten() else {
            emit(OperationEvent::TransferFailed {
                request_id: id,
                completed_locations: Vec::new(),
                message: crate::i18n::tr(
                    "The copy cannot be continued. Connect the drives it uses and try again.",
                ),
            });
            return;
        };
        if paste.items.is_empty() {
            let destination = gio_file_for_location(&paste.destination);
            let report = missing_report(&continuing.missing(), &destination, paste.move_sources);
            if !report.is_empty() {
                emit(OperationEvent::ItemsReported {
                    request_id: id,
                    report,
                });
            }
            PasteRecord::go_on(continuing, &paste)
                .close(Ending::Finished)
                .await;
            emit(OperationEvent::Pasted {
                request_id: id,
                locations: Vec::new(),
            });
            return;
        }
        run(paste, emit, pausing, Some(continuing)).await;
    });
    LoadHandle::pausable(gate, move || cancellable.cancel())
}

impl Continuing {
    pub(super) fn missing(&mut self) -> Vec<Location> {
        std::mem::take(&mut self.missing)
    }
}

/// Must not run on the main thread.
pub(in crate::adapters::local_operations) fn interrupted() -> Vec<InterruptedCopy> {
    journal::interrupted()
        .into_iter()
        .map(|record| InterruptedCopy {
            record: record.path().to_path_buf(),
            ready: record.header.drives_present(),
            moving: record.header.moving,
            sources: record
                .header
                .items
                .iter()
                .map(|item| Location::local(item.source.clone()))
                .collect(),
            destination: Location::local(record.header.destination),
        })
        .collect()
}

/// None without the drive: the hidden folder shows up as a leftover once it is back.
fn stages_present(record: &journal::Record) -> Vec<PathBuf> {
    if !record.header.destination_present() {
        return Vec::new();
    }
    let stages = record.items.iter().flat_map(|item| &item.stages);
    stages
        .map(|stage| record.header.destination.join(stage))
        .filter(|stage| stage.symlink_metadata().is_ok())
        .collect()
}

/// Removes what a cut-off paste left in its hidden folders. Nothing that has its name, and no
/// original, is touched.
pub(in crate::adapters::local_operations) async fn discard(record: PathBuf) -> Result<(), String> {
    let opened = gio::spawn_blocking(move || {
        journal::open_listed(&record).map(|record| (stages_present(&record), record))
    })
    .await;
    let Some((stages, record)) = opened.ok().flatten() else {
        return Ok(());
    };
    for stage in stages {
        delete_local_item(stage, gio::Cancellable::new(), None, Deadline::default())
            .await
            .map_err(|failure| crate::services::gio_error_message(&failure.error))?;
    }
    let _ = gio::spawn_blocking(move || record.journal.remove()).await;
    Ok(())
}
