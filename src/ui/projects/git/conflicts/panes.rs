// SPDX-License-Identifier: MIT

//! Lays out one conflict: both versions, and what the choice makes of them.

use std::borrow::Cow;

use crate::services::git::{Choice, Conflicted, Piece};

use super::super::diff::{MOST_LINES, Row};

/// Lines around the conflict.
const AROUND: usize = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Side {
    Mine,
    Theirs,
    Result,
}

impl Side {
    fn class(self) -> &'static str {
        match self {
            Self::Mine => "mine",
            Self::Theirs => "theirs",
            Self::Result => "result",
        }
    }
}

/// The lines of conflict number `index` and those around it, as `side` has them.
pub(super) fn rows(
    conflicted: &Conflicted,
    choices: &[Choice],
    index: usize,
    side: Side,
) -> Vec<Row> {
    let mut rows = Vec::new();
    let (mut line, mut conflict) = (1, 0);
    for piece in &conflicted.pieces {
        let is_conflict = matches!(piece, Piece::Conflict { .. });
        let text: Cow<'_, [u8]> = match piece {
            Piece::Same(text) => Cow::from(text),
            // The lines below an open conflict keep the numbers they have now.
            Piece::Conflict { mine, .. } if side == Side::Result && conflict != index => {
                chosen(piece, choices.get(conflict)).unwrap_or(Cow::from(mine))
            }
            Piece::Conflict { mine, theirs, .. } => match side {
                Side::Mine => Cow::from(mine),
                Side::Theirs => Cow::from(theirs),
                Side::Result => chosen(piece, choices.get(conflict)).unwrap_or_default(),
            },
        };
        let lines: Vec<&[u8]> = text.split_inclusive(|byte| *byte == b'\n').collect();
        let shown = match (is_conflict, conflict) {
            (true, at) if at == index => 0..lines.len().min(MOST_LINES),
            (false, at) if at == index => lines.len().saturating_sub(AROUND)..lines.len(),
            (false, at) if at == index + 1 => 0..lines.len().min(AROUND),
            _ => 0..0,
        };
        let class = if is_conflict { side.class() } else { "same" };
        rows.extend(shown.map(|number| Row::plain(line + number, lines[number], class)));
        line += lines.len();
        conflict += usize::from(is_conflict);
    }
    rows
}

/// What a choice puts in place of a conflict, `None` while it is open.
pub(super) fn chosen<'a>(piece: &'a Piece, choice: Option<&'a Choice>) -> Option<Cow<'a, [u8]>> {
    let Piece::Conflict { mine, theirs, .. } = piece else {
        return None;
    };
    match choice? {
        Choice::Open => None,
        Choice::Mine => Some(Cow::from(mine)),
        Choice::Theirs => Some(Cow::from(theirs)),
        Choice::Both => Some(Cow::from([mine.as_slice(), theirs].concat())),
        Choice::Own(own) => Some(Cow::from(own)),
    }
}

/// The conflict number `index`.
pub(super) fn conflict(conflicted: &Conflicted, index: usize) -> Option<&Piece> {
    let mut conflicts = conflicted
        .pieces
        .iter()
        .filter(|piece| matches!(piece, Piece::Conflict { .. }));
    conflicts.nth(index)
}

#[cfg(test)]
mod tests;
