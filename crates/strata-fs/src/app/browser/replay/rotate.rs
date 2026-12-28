// SPDX-License-Identifier: MIT

use crate::{model::Location, services::image_rotation::Turn};

use super::super::Browser;
use super::super::undo::{
    RememberedPress, UndoEntry, claim_replay, finish_replay, push_pending_redo, push_pending_undo,
    push_regenerated_undo, remember_press, retain_replay_locations, rotation_ended,
    rotation_started,
};

/// A rotation taken back or done again: turn `pictures` by `turn`, then finish it.
pub struct RotationReplay {
    redo: bool,
    generation: u64,
    pub pictures: Vec<Location>,
    pub turn: Turn,
}

impl Browser {
    /// Notes a rotation before it runs, so Undo waits for it instead of taking back an
    /// older change.
    pub fn begin_rotation(&self, pictures: Vec<Location>, turn: Turn) -> Option<u64> {
        let count = pictures.len();
        push_pending_undo(UndoEntry::Rotate { pictures, turn });
        let (generation, _) = claim_replay(false, None)?;
        rotation_started(false, generation, false, count);
        Some(generation)
    }

    /// Returns the Undo pressed meanwhile, for the caller to run now.
    #[must_use]
    pub fn finish_rotation(&self, generation: u64, turned: &[Location]) -> Option<RememberedPress> {
        retain_replay_locations(false, generation, turned);
        finish_replay(false, generation, false);
        rotation_ended(generation, turned.len())
    }

    /// Remembers an Undo or Redo pressed while a rotation runs. False when none runs or
    /// there is nothing to do after it.
    pub fn remember_replay(&self, redo: bool) -> bool {
        remember_press(redo)
    }

    pub fn replay_rotation(&self, redo: bool) -> Option<RotationReplay> {
        let (generation, entry) = self.pending_replay_entry(redo)?;
        let UndoEntry::Rotate { pictures, turn } = entry else {
            return None;
        };
        claim_replay(redo, Some(generation))?;
        rotation_started(redo, generation, true, pictures.len());
        Some(RotationReplay {
            redo,
            generation,
            pictures,
            turn: if redo { turn } else { turn.opposite() },
        })
    }

    /// Returns the Undo or Redo pressed meanwhile, for the caller to run now.
    #[must_use]
    pub fn finish_rotation_replay(
        &self,
        replay: &RotationReplay,
        turned: Vec<Location>,
    ) -> Option<RememberedPress> {
        let count = turned.len();
        finish_replay(replay.redo, replay.generation, true);
        if replay.redo {
            push_regenerated_undo(UndoEntry::Rotate {
                pictures: turned,
                turn: replay.turn,
            });
        } else {
            push_pending_redo(UndoEntry::Rotate {
                pictures: turned,
                turn: replay.turn.opposite(),
            });
        }
        rotation_ended(replay.generation, count)
    }
}
