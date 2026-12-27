// SPDX-License-Identifier: MIT
//! What the undo history shows of itself: one step per undo, newest first.

use crate::{model::Location, services::image_rotation::Turn};

use super::{PENDING_UNDO, PendingUndo, UndoEntry};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum UndoAction {
    Trashed,
    MovedTo(Option<Location>),
    AddedTo(Option<Location>),
    RenamedTo(String),
    GroupedInto(Location),
    Rotated(Turn),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UndoStep {
    pub action: UndoAction,
    /// How many items the step covers, and one of them as it was before a rename or move.
    pub items: usize,
    pub first: Location,
    /// Being undone or redone right now.
    pub running: bool,
    batch: Option<u64>,
}

pub fn undo_steps(redo: bool) -> Vec<UndoStep> {
    PENDING_UNDO.with(|pending| steps(pending.borrow().stack(redo)))
}

fn steps(stack: &[PendingUndo]) -> Vec<UndoStep> {
    let mut steps: Vec<UndoStep> = Vec::new();
    for pending in stack.iter().rev() {
        if let Some(last) = steps.last_mut()
            && last.batch.is_some()
            && last.batch == pending.batch
        {
            last.items += 1;
            last.running |= pending.claimed;
            continue;
        }
        let Some((action, items, first)) = describe(&pending.entry) else {
            continue;
        };
        steps.push(UndoStep {
            action,
            items,
            first,
            running: pending.claimed,
            batch: pending.batch,
        });
    }
    steps
}

fn describe(entry: &UndoEntry) -> Option<(UndoAction, usize, Location)> {
    match entry {
        UndoEntry::Trash { locations, .. } => Some((
            UndoAction::Trashed,
            locations.len(),
            locations.first()?.clone(),
        )),
        UndoEntry::Move(records) => {
            let first = records.first()?;
            Some((
                UndoAction::MovedTo(first.current.parent()),
                records.len(),
                first.original.clone(),
            ))
        }
        UndoEntry::Copy(locations) => added(locations.iter()),
        UndoEntry::Merge {
            created,
            overwritten,
            ..
        } => added(created.iter().chain(overwritten)),
        UndoEntry::Rename(record) => Some((
            UndoAction::RenamedTo(record.current.display_name()),
            1,
            record.original.clone(),
        )),
        UndoEntry::Group { folder, records } => Some((
            UndoAction::GroupedInto(folder.clone()),
            records.len(),
            records.first()?.original.clone(),
        )),
        UndoEntry::Rotate { pictures, turn } => Some((
            UndoAction::Rotated(*turn),
            pictures.len(),
            pictures.first()?.clone(),
        )),
    }
}

fn added<'a>(
    mut locations: impl Iterator<Item = &'a Location>,
) -> Option<(UndoAction, usize, Location)> {
    let first = locations.next()?.clone();
    Some((
        UndoAction::AddedTo(first.parent()),
        1 + locations.count(),
        first,
    ))
}

#[cfg(test)]
mod tests;
