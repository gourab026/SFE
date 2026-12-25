// SPDX-License-Identifier: MIT

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};

use crate::app::copy_turns::CopyControl;
use crate::services::{
    LoadHandle, OperationEvent, OperationRequestId, ReplacedOriginal, TransferReport,
};

use super::super::push_background_undo;
use super::{
    Browser, BrowserEvent, MergeUndoState, OperationCompletion, OperationContext, UndoEntry,
    moved_locations, moved_target, replaced_archive_undo,
};

pub(crate) struct BackgroundOperation {
    pub(crate) load: RefCell<Option<LoadHandle>>,
    /// Kept so the copy's turn ends with the operation.
    _copy: Option<Rc<CopyControl>>,
    pub(crate) cancel_pending: Cell<bool>,
    pub(crate) cancel_requested: Cell<bool>,
    copying: bool,
    moving: bool,
    /// Where each item moved so far landed, including before the move was hidden.
    moved_to: RefCell<HashMap<crate::model::Location, crate::model::Location>>,
    deleting: bool,
    deletion_permanent: bool,
    destination: Option<crate::model::Location>,
    reveal: bool,
    created: RefCell<Vec<crate::model::Location>>,
    merged: RefCell<MergeUndoState>,
    report: RefCell<TransferReport>,
}

impl BackgroundOperation {
    fn transfers(&self) -> bool {
        self.copying || self.moving
    }

    fn completion(&self, event: &OperationEvent) -> OperationCompletion {
        OperationCompletion {
            moving: if self.moving {
                Some(true)
            } else {
                self.copying.then_some(false)
            },
            deleting: self.deleting,
            deletion_permanent: self.deletion_permanent,
            restoring: false,
            recovering: false,
            archiving: !self.copying && !self.moving && !self.deleting,
            destination: self.destination.clone(),
            reveal: self.reveal,
            undoing: false,
            reveal_locations: self.reveal_locations(event),
        }
    }

    /// A copy reveals what it created; a move reveals where its sources landed.
    fn reveal_locations(&self, event: &OperationEvent) -> Vec<crate::model::Location> {
        let OperationEvent::Pasted { locations, .. } = event else {
            return self.created.borrow().clone();
        };
        match (&self.destination, self.moving) {
            (Some(destination), true) => {
                let moved_to = self.moved_to.borrow();
                locations
                    .iter()
                    .filter_map(|source| moved_target(source, destination, &moved_to))
                    .collect()
            }
            _ => self.created.borrow().clone(),
        }
    }
}

impl Browser {
    /// Records the transfer's undo and returns the items it moved.
    fn finish_background_transfer(
        self: &Rc<Self>,
        job: &BackgroundOperation,
        completion: &OperationCompletion,
        event: &OperationEvent,
        trashed: &HashMap<crate::model::Location, crate::services::ItemIdentity>,
    ) -> Vec<crate::model::Location> {
        let moved = if job.moving {
            moved_locations(event)
        } else {
            Vec::new()
        };
        let kept_out_of_undo = completion.record_transfer_undo(
            (&moved, &job.moved_to.borrow(), &job.report.borrow()),
            job.created.take(),
            (job.merged.take(), trashed),
            push_background_undo,
        );
        job.report.borrow_mut().kept_out_of_undo = kept_out_of_undo;
        for location in &moved {
            self.retire_recent_target(location);
        }
        moved
    }

    pub fn backgroundable_operation(&self) -> Option<OperationRequestId> {
        self.current_operation.get().filter(|_| {
            self.operation_backgroundable.get()
                && self.undo_claim.borrow().is_none()
                && self.redo_claim.borrow().is_none()
        })
    }

    pub fn operation_description(&self) -> String {
        self.operation_description.borrow().clone()
    }

    pub fn operation_destination_description(&self) -> String {
        self.operation_destination_description.borrow().clone()
    }

    pub fn background_file_operation(self: &Rc<Self>, request_id: OperationRequestId) -> bool {
        if self.backgroundable_operation() != Some(request_id) {
            return false;
        }
        let transfer = self.transfer_operation.take();
        let job = Rc::new(BackgroundOperation {
            load: RefCell::new(self.operation_load.take()),
            _copy: self.copy_control.take(),
            cancel_pending: Cell::new(self.transfer_cancel_pending.replace(false)),
            cancel_requested: Cell::new(self.operation_cancel_requested.get()),
            copying: transfer == Some(false),
            moving: transfer == Some(true),
            moved_to: RefCell::new(self.moved_items.take()),
            deleting: self.deletion_operation.replace(false),
            deletion_permanent: self.deletion_permanent.replace(false),
            destination: self.transfer_destination.take(),
            reveal: self.transfer_reveal.replace(true),
            created: RefCell::new(self.created_locations.take()),
            merged: RefCell::new(self.merged_undo.take()),
            report: RefCell::new(self.transfer_report.take()),
        });
        self.background_operations
            .borrow_mut()
            .insert(request_id, job);
        self.current_operation.set(None);
        self.archive_operation.set(false);
        self.operation_backgroundable.set(false);
        self.operation_description.borrow_mut().clear();
        self.operation_destination_description.borrow_mut().clear();
        let changes = self.deferred_file_operation_changes.take();
        self.flush_deferred_file_operation_changes(changes);
        true
    }

    pub fn has_foreground_operation(&self) -> bool {
        self.current_operation.get().is_some()
    }

    pub fn has_background_operations(&self) -> bool {
        !self.background_operations.borrow().is_empty()
    }

    /// Whether a copy or move still runs, or still removes what it left unfinished.
    pub fn has_running_transfer(&self) -> bool {
        let foreground = self.has_foreground_operation() && self.transfer_operation.get().is_some();
        foreground
            || self
                .background_operations
                .borrow()
                .values()
                .any(|job| job.transfers())
    }

    pub fn cancel_transfers(&self) {
        let transfers: Vec<_> = self
            .background_operations
            .borrow()
            .iter()
            .filter(|(_, job)| job.transfers())
            .map(|(id, _)| *id)
            .collect();
        for id in transfers {
            self.cancel_operation(id);
        }
        if self.transfer_operation.get().is_some() {
            self.cancel_file_operation();
        }
    }

    pub fn cancel_background_operations(&self) {
        let ids: Vec<_> = self
            .background_operations
            .borrow()
            .keys()
            .copied()
            .collect();
        for id in ids {
            self.cancel_operation(id);
        }
    }

    pub fn cancel_operation(&self, request_id: OperationRequestId) {
        let job = self
            .background_operations
            .borrow()
            .get(&request_id)
            .cloned();
        if let Some(job) = job {
            job.cancel_requested.set(true);
            job.cancel_pending.set(job.copying || job.moving);
            let load = job.load.take();
            drop(load);
        } else if self.is_current_operation(request_id) {
            self.cancel_file_operation();
        }
    }

    pub(super) fn handle_background_operation(
        self: &Rc<Self>,
        context: &OperationContext,
        event: OperationEvent,
        job: Rc<BackgroundOperation>,
    ) {
        let emit = |event| {
            self.emit(BrowserEvent::BackgroundOperation {
                request_id: context.request_id,
                event: Box::new(event),
            })
        };
        match event {
            OperationEvent::TransferProgress {
                completed_items,
                completed_files,
                total_files,
                current_file,
                current_file_bytes,
                transferred_bytes,
                total_bytes,
                created_location,
                ..
            } => {
                if let Some(location) = created_location {
                    job.created.borrow_mut().push(location);
                }
                emit(BrowserEvent::TransferProgress {
                    completed_items,
                    completed_files,
                    total_files,
                    current_file,
                    current_file_bytes,
                    transferred_bytes,
                    total_bytes,
                });
            }
            OperationEvent::DeleteProgress {
                completed, total, ..
            } => {
                emit(BrowserEvent::DeletionProgress { completed, total });
            }
            OperationEvent::DeleteEntriesRemoved { removed, .. } => {
                emit(BrowserEvent::DeletionEntriesRemoved { removed });
            }
            OperationEvent::Merged {
                source,
                created,
                overwritten,
                placed,
                ..
            } => job
                .merged
                .borrow_mut()
                .merged(source, created, overwritten, placed),
            OperationEvent::ItemsReported { report, .. } => {
                job.merged.borrow_mut().rename(&report.renamed);
                job.report.borrow_mut().extend(report);
            }
            OperationEvent::FlushingToDevice { .. } => {
                emit(BrowserEvent::FlushingToDevice);
            }
            OperationEvent::SpaceShort { short, .. } => emit(BrowserEvent::SpaceShort(short)),
            OperationEvent::ItemMoved {
                from, to, merged, ..
            } => {
                if !merged {
                    job.moved_to.borrow_mut().insert(from, to);
                }
            }
            OperationEvent::ItemTrashed { .. }
            | OperationEvent::ItemRestored { .. }
            | OperationEvent::ItemKept { .. } => {}
            OperationEvent::ArchiveStarted { total, .. } => {
                emit(BrowserEvent::ArchiveStarted { total });
            }
            OperationEvent::ArchiveProgress {
                completed, total, ..
            } => {
                emit(BrowserEvent::ArchiveProgress { completed, total });
            }
            event => {
                // Finalize only this request; foreground selection/removal and replay
                // state belongs to a different operation and must remain untouched.
                self.background_operations
                    .borrow_mut()
                    .remove(&context.request_id);
                let completion = job.completion(&event);
                let trashed = context.location_changes.trashed.take();
                completion.record_trash_undo(&event, &trashed, push_background_undo);
                if job.copying || job.moving {
                    let moved =
                        self.finish_background_transfer(&job, &completion, &event, &trashed);
                    emit(BrowserEvent::TransferFinished {
                        moved_locations: moved,
                    });
                }
                let mut report = job.report.take();
                report.follow_renames();
                match event {
                    OperationEvent::Pasted { .. } => {
                        let revealed = completion.destination.clone().filter(|_| {
                            self.last_started_operation() == Some(context.request_id)
                                && self.can_reveal_completed_transfer(context, &completion)
                        });
                        self.refresh_unmonitored_operation_locations(context, revealed.as_ref());
                        if let Some(destination) = revealed {
                            emit(BrowserEvent::TransferReveal {
                                destination,
                                locations: completion.reveal_locations,
                            });
                        }
                        emit(BrowserEvent::TransferCompleted {
                            not_copied: report.not_copied(),
                        });
                    }
                    OperationEvent::Deleted { locations, .. } => {
                        self.refresh_unmonitored_operation_locations(context, None);
                        self.remove_deleted_locations(&locations, &[]);
                        emit(BrowserEvent::DeletionFinished { succeeded: true });
                    }
                    OperationEvent::CompletedWithErrors {
                        deleted_locations,
                        retryable_locations,
                        has_non_retryable_failures,
                        message,
                        blocker,
                        ..
                    } => {
                        self.refresh_unmonitored_operation_locations(context, None);
                        self.remove_deleted_locations(&deleted_locations, &[]);
                        let parents: std::collections::HashSet<_> = retryable_locations
                            .iter()
                            .filter_map(crate::model::Location::parent)
                            .filter(|parent| parent.native_path().is_some())
                            .collect();
                        self.refresh_columns_at_many(&parents);
                        emit(BrowserEvent::OperationCompletedWithErrors {
                            retryable_locations,
                            has_non_retryable_failures,
                            message,
                            blocker,
                            report: std::mem::take(&mut report),
                        });
                    }
                    OperationEvent::Compressed {
                        archive_name,
                        archive,
                        original,
                        placed,
                        ..
                    } => {
                        self.refresh_unmonitored_operation_locations(context, None);
                        match original {
                            Some(ReplacedOriginal::Trashed(original)) => push_background_undo(
                                replaced_archive_undo(archive, original, placed),
                            ),
                            Some(ReplacedOriginal::Deleted) => {}
                            None => push_background_undo(UndoEntry::Copy(vec![archive])),
                        }
                        let can_reveal = self.last_started_operation() == Some(context.request_id)
                            && self.validation_generation.get() == context.navigation_generation
                            && self.active_location() == context.origin;
                        emit(BrowserEvent::ArchiveCompleted {
                            select_name: if can_reveal {
                                archive_name
                            } else {
                                String::new()
                            },
                        });
                    }
                    OperationEvent::Cancelled { result, .. } => {
                        let mut affected_locations = context.refresh_locations.clone();
                        affected_locations.extend(result.affected_locations);
                        if job.deleting {
                            self.remove_deleted_locations(&result.completed, &[]);
                        }
                        emit(BrowserEvent::OperationCancelled {
                            completed: result.completed.len(),
                            failed: result.failed.len(),
                            not_attempted: result.not_attempted.len(),
                            affected_locations,
                            report: std::mem::take(&mut report),
                        });
                    }
                    OperationEvent::Failed {
                        message,
                        password_failure,
                        ..
                    } => {
                        self.refresh_columns_at_or_below(&context.refresh_locations);
                        emit(BrowserEvent::OperationFailed {
                            message,
                            password_failure,
                            report: std::mem::take(&mut report),
                        });
                    }
                    OperationEvent::TransferFailed { message, .. } => {
                        self.refresh_columns_at_or_below(&context.refresh_locations);
                        emit(BrowserEvent::OperationFailed {
                            message,
                            password_failure: None,
                            report: std::mem::take(&mut report),
                        });
                    }
                    _ => emit(BrowserEvent::OperationFailed {
                        message: crate::i18n::tr(
                            "The background operation returned an unexpected result.",
                        ),
                        password_failure: None,
                        report: std::mem::take(&mut report),
                    }),
                }
                if !report.is_empty() {
                    emit(BrowserEvent::ItemsReported { report });
                }
                let load = job.load.take();
                drop(load);
            }
        }
    }
}
