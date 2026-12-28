// SPDX-License-Identifier: MIT
//! Undo or Redo pressed while a rotation still runs: remembered, and run when it ends.

use super::{PENDING_UNDO, UndoState};

/// What to replay once a rotation has ended.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RememberedPress {
    Undo,
    Redo,
}

/// The change a press was meant for, so that it never takes back another one.
#[derive(Clone, Copy)]
enum Target {
    Step(u64),
    /// The step the running replay records when it ends.
    Counterpart,
}

/// The rotation that runs now.
pub(super) struct Rotating {
    redo: bool,
    generation: u64,
    /// Whether it takes a step back or does it again, rather than being a new change.
    replays: bool,
    /// The newest step when it started.
    started_at: u64,
    pictures: usize,
    pressed: Option<(bool, Target)>,
}

impl UndoState {
    fn target_of(&self, redo: bool) -> Option<Target> {
        let running = self.rotating.as_ref()?;
        let stack = self.stack(redo);
        let newest = stack.last().map(|step| step.generation);
        if newest.is_some_and(|newest| newest > running.started_at) {
            return None;
        }
        if !running.replays {
            return (!redo).then_some(Target::Step(running.generation));
        }
        if redo != running.redo {
            return Some(Target::Counterpart);
        }
        let below = stack
            .iter()
            .position(|step| step.generation == running.generation)?
            .checked_sub(1)?;
        Some(Target::Step(stack[below].generation))
    }
}

pub(in crate::app::browser) fn rotation_started(
    redo: bool,
    generation: u64,
    replays: bool,
    pictures: usize,
) {
    PENDING_UNDO.with(|pending| {
        let mut pending = pending.borrow_mut();
        pending.rotating = Some(Rotating {
            redo,
            generation,
            replays,
            started_at: pending.next_generation,
            pictures,
            pressed: None,
        });
    });
}

/// Keeps the newest press only: a held key must not undo one change after another.
pub(in crate::app::browser) fn remember_press(redo: bool) -> bool {
    PENDING_UNDO.with(|pending| {
        let mut pending = pending.borrow_mut();
        let Some(target) = pending.target_of(redo) else {
            return false;
        };
        if let Some(running) = &mut pending.rotating {
            running.pressed = Some((redo, target));
        }
        true
    })
}

/// The press to run now that the rotation has ended and its steps are recorded. One that
/// failed in part forgets the press, whose user expected something else.
pub(in crate::app::browser) fn rotation_ended(
    generation: u64,
    turned: usize,
) -> Option<RememberedPress> {
    PENDING_UNDO.with(|pending| {
        let mut pending = pending.borrow_mut();
        let ended = pending
            .rotating
            .take_if(|running| running.generation == generation)?;
        let (redo, target) = ended.pressed?;
        let newest = pending.stack(redo).last()?;
        let meant = match target {
            Target::Step(step) => newest.generation == step,
            Target::Counterpart => newest.generation > ended.started_at,
        };
        (meant && !newest.claimed && turned == ended.pictures).then_some(if redo {
            RememberedPress::Redo
        } else {
            RememberedPress::Undo
        })
    })
}
