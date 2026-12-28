// SPDX-License-Identifier: MIT

use super::mount_profile::MountProfile;
use super::space::{Room, confirm_room};
use super::*;

mod item;
mod recorded;

use recorded::{Continuing, Ending, Recordable};
pub(super) use recorded::{PasteRecord, continue_paste, discard, interrupted};

pub(super) fn paste(request: PasteRequest, emit: Rc<dyn Fn(OperationEvent)>) -> LoadHandle {
    let cancellable = gio::Cancellable::new();
    let gate = PauseGate::default();
    let pausing = (cancellable.clone(), gate.clone());
    let _task = glib::MainContext::default().spawn_local(run(request, emit, pausing, None));
    LoadHandle::pausable(gate, move || cancellable.cancel())
}

async fn run(
    request: PasteRequest,
    emit: Rc<dyn Fn(OperationEvent)>,
    (cancellable, gate): (gio::Cancellable, PauseGate),
    continuing: Option<Continuing>,
) {
    // A copy waiting its turn has not looked at any file yet.
    gate.opened().await;
    let Some((plan, state)) = prepare(request, emit, (cancellable, gate), continuing).await else {
        return;
    };
    if plan.is_continued() {
        item::Sequential::new(&plan, state).await.run().await;
        return;
    }
    let parallel = parallel_copy_plans(PastePlan {
        request: &plan.request,
        sources: &plan.sources,
        destination: &plan.destination,
        planned: &plan.planned,
        kinds: &plan.sizes.kinds,
        windows_disk: plan.profile.windows_disk(),
    })
    .await;
    match parallel {
        Some((plans, worker_count)) => run_parallel(&plan, state, &plans, worker_count).await,
        None => item::Sequential::new(&plan, state).await.run().await,
    }
}

/// What the paste worked out before it transfers anything. `operation` comes last so it
/// ends after everything that reports progress has gone.
struct Plan {
    request: PasteRequest,
    emit: Rc<dyn Fn(OperationEvent)>,
    cancellable: gio::Cancellable,
    destination: gio::File,
    sources: Vec<gio::File>,
    names: NamePolicy,
    profile: MountProfile,
    sizes: TransferSizes,
    crossing: Vec<bool>,
    planned: Vec<Option<Planned>>,
    targets: Vec<Option<gio::File>>,
    copying: Copying,
    progress: Rc<TransferProgressTracker>,
    opened: Cell<Option<Opened>>,
    record: Option<PasteRecord>,
    /// A drive went away before the end.
    cut_off: Cell<bool>,
    operation: Rc<ActiveOperation>,
}

/// What the paste changes as it goes.
struct State {
    settling: Settling,
    variants: CaseVariants,
    affected_locations: HashSet<Location>,
}

/// Emits why and returns `None` when the paste cannot start.
async fn prepare(
    request: PasteRequest,
    emit: Rc<dyn Fn(OperationEvent)>,
    (cancellable, gate): (gio::Cancellable, PauseGate),
    mut continuing: Option<Continuing>,
) -> Option<(Plan, State)> {
    let destination = gio_file_for_location(&request.destination);
    let request = in_copy_order(request, &destination);
    let affected_locations = source_folders(&request);
    let moved = if request.move_sources {
        release::natives(request.items.iter().map(|item| &item.source))
    } else {
        Vec::new()
    };
    let operation = Rc::new(ActiveOperation::begin(release::parents(&moved)));
    operation.include_folder(&request.destination);
    let sources = request
        .items
        .iter()
        .map(|item| gio_file_for_location(&item.source))
        .collect::<Vec<_>>();
    let names = NamePolicy::new(NameMode::Fix);
    let pasted_into = names
        .destination(&destination, &sources, &cancellable)
        .await;
    let max_file_size = pasted_into.profile.max_file_size;
    let sizes = match transfer_sizes(&sources, &cancellable, max_file_size).await {
        Ok(sizes) => sizes,
        Err(error) => {
            report_unsized(&request, &emit, &error, affected_locations);
            return None;
        }
    };
    let rules = names.applied(pasted_into.profile.names, pasted_into.profile.strictness);
    let crossing = pasted_into.fixing(&sizes.filesystems);
    let duplicate = duplicates(&sources, &destination, request.move_sources);
    let planned = match planned_paste(
        &request.items,
        &sources,
        &rules,
        (&crossing, &duplicate, &sizes.kinds),
    ) {
        Ok(planned) => planned,
        Err(error) => {
            emit(OperationEvent::TransferFailed {
                request_id: request.id,
                completed_locations: Vec::new(),
                message: placement_reason(error),
            });
            return None;
        }
    };
    let room = Room {
        request: &request,
        destination: &destination,
        profile: &pasted_into.profile,
        sizes: &sizes,
        crossing: &crossing,
        already: continuing.as_ref().map_or(0, |earlier| earlier.already),
    };
    if let Err(error) = confirm_room(room, &emit, &cancellable).await {
        report_unsized(&request, &emit, &error, affected_locations);
        return None;
    }
    let targets = planned
        .iter()
        .map(|planned| {
            planned
                .as_ref()
                .map(|planned| destination.child(&planned.target))
        })
        .collect::<Vec<_>>();
    release_sources(
        &operation,
        (&request, &targets, &duplicate),
        moved,
        &cancellable,
    )
    .await;
    let variants = CaseVariants::new(
        planned
            .iter()
            .enumerate()
            .filter_map(|(index, planned)| Some((index, planned.as_ref()?.target.clone()))),
    );
    let opened = Cell::new(Opened::now(&destination).await);
    let progress = TransferProgressTracker::pausable(
        request.id,
        (sizes.total, sizes.total_files),
        emit.clone(),
        gate,
    );
    progress.emit();
    let missing = continuing.as_mut().map(Continuing::missing);
    let record = match continuing {
        Some(earlier) => Some(PasteRecord::go_on(earlier, &request)),
        None => {
            PasteRecord::begin(Recordable {
                request: &request,
                destination: &destination,
                planned: &planned,
                duplicate: &duplicate,
                sizes: &sizes,
            })
            .await
        }
    };
    let mut settling = Settling::paste(&request, emit.clone(), progress.clone());
    settling.record = record.as_ref().map(PasteRecord::journal);
    let copying = Copying {
        progress: Some(progress.clone()),
        names: names.clone(),
        verify: request.verify,
        leave_out: true,
        ..Copying::default()
    };
    let state = State {
        settling,
        variants,
        affected_locations,
    };
    let plan = Plan {
        request,
        emit,
        cancellable,
        destination,
        sources,
        names,
        profile: pasted_into.profile,
        sizes,
        crossing,
        planned,
        targets,
        copying,
        progress,
        opened,
        record,
        cut_off: Cell::new(false),
        operation,
    };
    plan.report_missing(&missing.unwrap_or_default());
    Some((plan, state))
}

fn source_folders(request: &PasteRequest) -> HashSet<Location> {
    let mut affected_locations = HashSet::from([request.destination.clone()]);
    for parent in request.items.iter().filter_map(|item| item.source.parent()) {
        affected_locations.insert(parent);
    }
    affected_locations
}

fn report_unsized(
    request: &PasteRequest,
    emit: &Rc<dyn Fn(OperationEvent)>,
    error: &glib::Error,
    affected_locations: HashSet<Location>,
) {
    if was_cancelled(error) {
        emit(cancelled_event(
            request.id,
            Vec::new(),
            Vec::new(),
            request
                .items
                .iter()
                .map(|item| item.source.clone())
                .collect(),
            affected_locations,
        ));
        return;
    }
    // Too large for FAT32, which the error says.
    emit(OperationEvent::TransferFailed {
        request_id: request.id,
        completed_locations: Vec::new(),
        message: error.message().to_owned(),
    });
}

fn targets_of<'a>(
    (request, targets, duplicate): (&'a PasteRequest, &'a [Option<gio::File>], &'a [bool]),
    conflict: TransferConflict,
) -> impl Iterator<Item = &'a gio::File> {
    request
        .items
        .iter()
        .zip(targets)
        .zip(duplicate)
        .filter(move |((item, _), duplicate)| item.conflict == conflict && !**duplicate)
        .filter_map(|((_, target), _)| target.as_ref())
}

async fn release_sources(
    operation: &ActiveOperation,
    planned: (&PasteRequest, &[Option<gio::File>], &[bool]),
    moved: Vec<PathBuf>,
    cancellable: &gio::Cancellable,
) {
    operation
        .include_trees(targets_of(planned, TransferConflict::Merge).filter_map(location_for_file));
    let replaced =
        targets_of(planned, TransferConflict::ReplaceExisting).filter_map(gio::File::path);
    operation
        .release(moved.into_iter().chain(replaced).collect(), cancellable)
        .await;
}

impl Plan {
    fn report_not_copied<'a>(&self, failed: impl IntoIterator<Item = &'a (usize, glib::Error)>) {
        for (index, error) in failed {
            let name = transfer_source_name(&self.sources[*index]).unwrap_or_default();
            self.report_left(*index, failure_reason(&name.to_string_lossy(), error));
        }
    }

    /// For the items a transfer that ended early did not start.
    fn report_not_reached(&self, from: usize) {
        for index in from..self.request.items.len() {
            let name = transfer_source_name(&self.sources[index]).unwrap_or_default();
            self.report_left(index, not_reached(&name.to_string_lossy()));
        }
    }

    fn report_left(&self, index: usize, reason: String) {
        self.progress.report(not_copied(
            &self.request.items[index].source,
            &self.destination,
            reason,
            self.request.move_sources,
        ));
    }

    async fn written(&self, paths: Vec<PathBuf>) -> WrittenPaths {
        self.names.paces.finish().await;
        WrittenPaths {
            paths,
            opened: self.opened.take(),
        }
    }

    async fn stop(&self, written_paths: &[PathBuf], stop: TransferStop) {
        let ending = self.ending(stop.failure.as_ref());
        let written = if stop.skip_flush {
            WrittenPaths::default()
        } else {
            self.written(written_paths.to_vec()).await
        };
        self.close_record(ending).await;
        stop_transfer(written, &self.emit, self.request.id, stop).await;
    }

    async fn finish(&self, written_paths: Vec<PathBuf>, state: State) {
        let completed = state.settling.completed();
        if !flush_removable_writes(
            self.written(written_paths).await,
            &self.cancellable,
            &self.emit,
            self.request.id,
            &completed,
            state.affected_locations,
        )
        .await
        {
            let ending = match self.cancellable.is_cancelled() {
                true => Ending::Cancelled,
                false => Ending::CutOff,
            };
            self.close_record(ending).await;
            return;
        }
        self.close_record(Ending::Finished).await;
        (self.emit)(OperationEvent::Pasted {
            request_id: self.request.id,
            locations: completed,
        });
    }
}

async fn run_parallel(
    plan: &Plan,
    mut state: State,
    plans: &[ParallelCopyPlan],
    worker_count: usize,
) {
    for copy in plans {
        state
            .affected_locations
            .insert(plan.request.items[copy.index].source.clone());
        state
            .affected_locations
            .insert(copy.target_location.clone());
    }
    let outcome = ParallelCopy {
        plans,
        sizes: &plan.sizes,
        worker_count,
        transferring: Transferring {
            moving: plan.request.move_sources,
            cancellable: plan.cancellable.clone(),
            copying: plan.copying.clone(),
        },
        settling: &mut state.settling,
        record: plan.record.as_ref(),
        variants: &mut state.variants,
    }
    .run()
    .await;
    state.settling.finish().await;
    let ended = outcome.ended() || outcome.next < plans.len();
    let nothing_copied = !outcome.failed.is_empty() && state.settling.completed().is_empty();
    if ended || nothing_copied || state.settling.failure().is_some() {
        stop_parallel(plan, state, &outcome).await;
        return;
    }
    plan.report_not_copied(&outcome.failed);
    plan.finish(outcome.written_paths, state).await;
}

async fn stop_parallel(plan: &Plan, state: State, outcome: &ParallelCopyOutcome) {
    let items = &plan.request.items;
    let (cut_off, failures): (Vec<_>, Vec<_>) = outcome
        .failed
        .iter()
        .partition(|(_, error)| was_cancelled(error));
    let mut failed = state.settling.failed();
    failed.extend(
        failures
            .iter()
            .map(|(index, _)| items[*index].source.clone()),
    );
    let failure_error = failures
        .iter()
        .find(|(_, error)| ends_transfer(error))
        .or(failures.first())
        .map(|(_, error)| error);
    if items.len() > 1 {
        plan.report_not_copied(failures.iter().copied());
    }
    if let Some(error) = failure_error {
        plan.note_failure(error);
    }
    if failure_error.is_some_and(ends_transfer) {
        plan.report_not_reached(outcome.next);
    }
    let (failure, skip_flush) = failure_error.map_or((None, false), |error| {
        copy_failure_on_fat32(error, plan.profile.max_file_size.is_some())
    });
    let stop = TransferStop {
        completed: state.settling.completed(),
        failed,
        not_attempted: cut_off
            .iter()
            .map(|(index, _)| &items[*index])
            .chain(&items[outcome.next..])
            .map(|item| item.source.clone())
            .collect(),
        affected_locations: state.affected_locations,
        failure: joined_failures(failure, state.settling.failure()),
        skip_flush,
    };
    plan.stop(&outcome.written_paths, stop).await;
}
