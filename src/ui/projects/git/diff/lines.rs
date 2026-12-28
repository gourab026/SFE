// SPDX-License-Identifier: MIT

//! Lays a diff out as rows with the line numbers of both versions.

use std::ops::Range;

use crate::services::git::{Diff, Hunk, LineKind};

/// More would take long to lay out and nobody reads them.
pub(in crate::ui::projects::git) const MOST_LINES: usize = 20_000;
/// Longer lines are cut on screen only.
const MOST_CHARS: usize = 1000;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(in crate::ui::projects::git) struct Row {
    pub(super) kind: RowKind,
    pub(super) text: String,
    /// The changes the tick of this row stands for, by their number in the diff.
    pub(super) covers: Range<usize>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum RowKind {
    /// The heading of the lines below it.
    Block,
    Line {
        kind: LineKind,
        old: Option<usize>,
        new: Option<usize>,
    },
    /// A line of one version only, with its number and the look it has.
    Plain { number: usize, class: &'static str },
}

impl Row {
    pub(in crate::ui::projects::git) fn plain(
        number: usize,
        text: &[u8],
        class: &'static str,
    ) -> Self {
        Self {
            kind: RowKind::Plain { number, class },
            text: shown(text),
            covers: 0..0,
        }
    }
}

pub(in crate::ui::projects::git) fn rows_of(diff: &Diff) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut number = 0;
    // How much further down a line is in the new version.
    let mut moved: isize = 0;
    let mut left = MOST_LINES;
    for hunk in &diff.hunks {
        if left == 0 {
            break;
        }
        let changes = count(hunk, |kind| kind != LineKind::Same);
        let old_from = hunk.before + 1;
        let new_from = old_from.saturating_add_signed(moved);
        rows.push(Row {
            kind: RowKind::Block,
            text: heading(hunk, old_from, new_from),
            covers: number..number + changes,
        });
        let (mut old, mut new, mut change) = (old_from, new_from, number);
        for line in hunk.lines.iter().take(left) {
            let (is_old, is_new) = (line.kind != LineKind::Added, line.kind != LineKind::Removed);
            let is_change = line.kind != LineKind::Same;
            rows.push(Row {
                kind: RowKind::Line {
                    kind: line.kind,
                    old: is_old.then_some(old),
                    new: is_new.then_some(new),
                },
                text: shown(&line.text),
                covers: change..change + usize::from(is_change),
            });
            old += usize::from(is_old);
            new += usize::from(is_new);
            change += usize::from(is_change);
        }
        left = left.saturating_sub(hunk.lines.len());
        number += changes;
        moved += count(hunk, |kind| kind == LineKind::Added).cast_signed();
        moved -= count(hunk, |kind| kind == LineKind::Removed).cast_signed();
    }
    rows
}

fn count(hunk: &Hunk, matches: impl Fn(LineKind) -> bool) -> usize {
    hunk.lines.iter().filter(|line| matches(line.kind)).count()
}

/// Such as `@@ -18,5 +18,6 @@ total`, as Git writes it.
fn heading(hunk: &Hunk, old_from: usize, new_from: usize) -> String {
    let range = |from: usize, lines: usize| {
        let from = if lines == 0 { from - 1 } else { from };
        format!("{from},{lines}")
    };
    let old = range(old_from, count(hunk, |kind| kind != LineKind::Added));
    let new = range(new_from, count(hunk, |kind| kind != LineKind::Removed));
    let heading = format!("@@ -{old} +{new} @@ {}", hunk.section);
    heading.trim_end().to_owned()
}

fn shown(text: &[u8]) -> String {
    let text = String::from_utf8_lossy(text);
    let text = text.trim_end_matches(['\n', '\r']);
    let clean = |letter: char| match letter {
        // A label would end there.
        '\0' => '\u{fffd}',
        other => other,
    };
    text.chars().take(MOST_CHARS).map(clean).collect()
}

#[cfg(test)]
mod tests;
