// SPDX-License-Identifier: MIT

use crate::{model::Location, services::image_rotation::Turn};

use super::super::Browser;
use super::super::undo::{
    UndoEntry, claim_replay, finish_replay, push_pending_redo, push_pending_undo,
    push_regenerated_undo, retain_replay_locations,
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
        push_pending_undo(UndoEntry::Rotate { pictures, turn });
        claim_replay(false, None).map(|(generation, _)| generation)
    }

    pub fn finish_rotation(&self, generation: u64, turned: &[Location]) {
        retain_replay_locations(false, generation, turned);
        finish_replay(false, generation, false);
    }

    pub fn replay_rotation(&self, redo: bool) -> Option<RotationReplay> {
        let (generation, entry) = self.pending_replay_entry(redo)?;
        let UndoEntry::Rotate { pictures, turn } = entry else {
            return None;
        };
        claim_replay(redo, Some(generation))?;
        Some(RotationReplay {
            redo,
            generation,
            pictures,
            turn: if redo { turn } else { turn.opposite() },
        })
    }

    pub fn finish_rotation_replay(&self, replay: &RotationReplay, turned: Vec<Location>) {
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
    }
}
