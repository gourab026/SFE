// SPDX-License-Identifier: MIT
//! Renames from one bulk rename share a batch: one undo or redo replays them all,
//! one rename after another, and the history limit counts them as one step.

use super::{MAX_UNDO_HISTORY, PENDING_UNDO, PendingUndo, UndoEntry, UndoState};

impl UndoState {
    pub(super) fn push_batched(&mut self, redo: bool, entry: UndoEntry, batch: Option<u64>) {
        let generation = self.next_generation.saturating_add(1);
        self.next_generation = generation;
        let stack = self.stack_mut(redo);
        stack.push(PendingUndo {
            background: false,
            generation,
            completed: None,
            entry,
            claimed: false,
            batch,
        });
        trim_to_history_limit(stack);
    }
}

/// Drops the oldest unclaimed steps past the limit, a whole batch at a time.
fn trim_to_history_limit(stack: &mut Vec<PendingUndo>) {
    while steps(stack) > MAX_UNDO_HISTORY {
        let newest = stack.len() - 1;
        let Some(index) = stack[..newest].iter().position(|pending| !pending.claimed) else {
            break;
        };
        let before = stack.len();
        match stack[index].batch {
            Some(batch) if stack[newest].batch != Some(batch) => {
                stack.retain(|pending| pending.claimed || pending.batch != Some(batch));
            }
            _ => {
                stack.remove(index);
            }
        }
        if stack.len() == before {
            break;
        }
    }
}

/// Entries in a row from one batch count once.
fn steps(stack: &[PendingUndo]) -> usize {
    stack
        .iter()
        .enumerate()
        .filter(|(index, pending)| {
            pending.batch.is_none() || *index == 0 || stack[index - 1].batch != pending.batch
        })
        .count()
}

pub(in crate::app::browser) fn new_undo_batch() -> u64 {
    PENDING_UNDO.with(|pending| {
        let mut pending = pending.borrow_mut();
        pending.next_batch = pending.next_batch.saturating_add(1);
        pending.next_batch
    })
}

/// The batch of the entry a replay claimed.
pub(in crate::app::browser) fn replay_batch_of(redo: bool, generation: u64) -> Option<u64> {
    PENDING_UNDO.with(|pending| {
        pending
            .borrow()
            .stack(redo)
            .iter()
            .find(|pending| pending.generation == generation)
            .and_then(|pending| pending.batch)
    })
}

/// Runs `push` so the counterpart a replay records joins the replayed entry's batch.
pub(in crate::app::browser) fn in_replay_batch(batch: Option<u64>, push: impl FnOnce()) {
    PENDING_UNDO.with(|pending| pending.borrow_mut().replay_batch = batch);
    push();
    PENDING_UNDO.with(|pending| pending.borrow_mut().replay_batch = None);
}

/// The rename of `batch` now on top of the stack, which the replay continues with.
pub(in crate::app::browser) fn next_batched_rename(redo: bool, batch: u64) -> Option<u64> {
    PENDING_UNDO.with(|pending| {
        let pending = pending.borrow();
        let top = pending.stack(redo).last()?;
        (!top.claimed && top.batch == Some(batch) && matches!(top.entry, UndoEntry::Rename(_)))
            .then_some(top.generation)
    })
}
