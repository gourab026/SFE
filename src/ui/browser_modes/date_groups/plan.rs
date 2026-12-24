// SPDX-License-Identifier: MIT

//! Which month every entry belongs to and where the months sit in the scrolled content.

use std::{cmp::Reverse, ops::Range};

use crate::services::photo_dates::WallTime;

/// Rows of one grid. GTK keeps at most 30 rows of a grid alive around its focus.
pub(super) const GRID_ROWS: usize = 6;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) enum GroupKey {
    Folders,
    Month { year: i32, month: u8 },
    Undated,
}

impl GroupKey {
    pub(super) fn has_heading(self) -> bool {
        self != Self::Folders
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Dated {
    pub(super) folder: bool,
    pub(super) date: Option<WallTime>,
}

#[derive(Debug, Eq, PartialEq)]
pub(super) struct Group {
    pub(super) key: GroupKey,
    /// Positions in the listing.
    pub(super) items: Vec<u32>,
}

impl Dated {
    fn key(self) -> GroupKey {
        match self.date {
            _ if self.folder => GroupKey::Folders,
            Some(date) => GroupKey::Month {
                year: date.year,
                month: date.month,
            },
            None => GroupKey::Undated,
        }
    }

    fn rank(self) -> (u8, Reverse<Option<WallTime>>) {
        match self.key() {
            GroupKey::Folders => (0, Reverse(None)),
            GroupKey::Month { .. } => (1, Reverse(self.date)),
            GroupKey::Undated => (2, Reverse(None)),
        }
    }
}

/// Folders first, then the months with the newest first, then what has no date.
/// Entries of one moment, and folders, keep the order of the listing.
pub(super) fn group(entries: &[Dated]) -> Vec<Group> {
    let mut order: Vec<u32> = (0..entries.len() as u32).collect();
    order.sort_by_key(|position| entries[*position as usize].rank());
    let mut groups: Vec<Group> = Vec::new();
    for position in order {
        let key = entries[position as usize].key();
        match groups.last_mut().filter(|group| group.key == key) {
            Some(group) => group.items.push(position),
            None => groups.push(Group {
                key,
                items: vec![position],
            }),
        }
    }
    groups
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Metrics {
    pub(super) columns: usize,
    pub(super) row: i32,
    pub(super) heading: i32,
}

/// An entry by its group's place in the layout and its own place in the group.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Spot {
    pub(super) group: usize,
    pub(super) index: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::ui::browser_modes) enum Step {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Span {
    key: GroupKey,
    count: usize,
    top: i32,
}

/// One grid of a group.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Block {
    pub(super) key: GroupKey,
    pub(super) number: usize,
    pub(super) top: i32,
    pub(super) height: i32,
}

#[derive(Debug, Eq, PartialEq)]
pub(super) struct Layout {
    spans: Vec<Span>,
    metrics: Metrics,
    height: i32,
}

impl Layout {
    /// `groups` holds no empty group.
    pub(super) fn new(groups: impl Iterator<Item = (GroupKey, usize)>, metrics: Metrics) -> Self {
        let mut layout = Self {
            spans: Vec::new(),
            metrics,
            height: 0,
        };
        for (key, count) in groups {
            let top = layout.height;
            layout.spans.push(Span { key, count, top });
            layout.height =
                top + layout.heading_of(key) + layout.rows_height(count.div_ceil(metrics.columns));
        }
        layout
    }

    pub(super) fn height(&self) -> i32 {
        self.height
    }

    pub(super) fn metrics(&self) -> Metrics {
        self.metrics
    }

    fn heading_of(&self, key: GroupKey) -> i32 {
        if key.has_heading() {
            self.metrics.heading
        } else {
            0
        }
    }

    fn rows_height(&self, rows: usize) -> i32 {
        i32::try_from(rows)
            .unwrap_or(i32::MAX)
            .saturating_mul(self.metrics.row)
    }

    pub(super) fn grid_len(&self) -> usize {
        GRID_ROWS * self.metrics.columns
    }

    /// The entries of a group its grid number `number` shows.
    pub(super) fn grid_range(&self, count: usize, number: usize) -> Range<usize> {
        let start = (number * self.grid_len()).min(count);
        start..(start + self.grid_len()).min(count)
    }

    pub(super) fn grid_height(&self, items: usize) -> i32 {
        self.rows_height(items.div_ceil(self.metrics.columns))
    }

    pub(super) fn blocks(&self) -> impl Iterator<Item = Block> + '_ {
        self.spans.iter().flat_map(move |span| {
            let first = span.top + self.heading_of(span.key);
            (0..span.count.div_ceil(self.grid_len())).map(move |number| Block {
                key: span.key,
                number,
                top: first + self.rows_height(number * GRID_ROWS),
                height: self.grid_height(self.grid_range(span.count, number).len()),
            })
        })
    }

    pub(super) fn row_top(&self, spot: Spot) -> Option<i32> {
        let span = self.spans.get(spot.group)?;
        Some(
            span.top
                + self.heading_of(span.key)
                + self.rows_height(spot.index / self.metrics.columns),
        )
    }

    pub(super) fn group_top(&self, key: GroupKey) -> Option<i32> {
        self.spans
            .iter()
            .find(|span| span.key == key)
            .map(|span| span.top)
    }

    fn span_at(&self, y: i32) -> Option<usize> {
        self.spans.iter().rposition(|span| span.top <= y.max(0))
    }

    /// The first entry of the topmost row that is not entirely above `y`.
    pub(super) fn spot_at(&self, y: i32) -> Option<Spot> {
        let group = self.span_at(y)?;
        let span = self.spans[group];
        let into = (y - span.top - self.heading_of(span.key)).max(0);
        let row = into.checked_div(self.metrics.row).unwrap_or(0) as usize;
        let index = (row * self.metrics.columns).min(span.count.saturating_sub(1));
        Some(Spot { group, index })
    }

    /// The group at `y` and whether its own heading has scrolled away.
    pub(super) fn group_at(&self, y: i32) -> Option<(GroupKey, bool)> {
        let span = self.spans[self.span_at(y)?];
        Some((span.key, span.key.has_heading() && y > span.top))
    }

    /// Where an arrow key moves from `from`, over the edges of groups as within one.
    pub(super) fn step(&self, from: Spot, step: Step) -> Option<Spot> {
        let columns = self.metrics.columns;
        let count = self.spans.get(from.group)?.count;
        let within = |index| Spot { index, ..from };
        let next = || Some((from.group + 1, self.spans.get(from.group + 1)?.count));
        let previous = || {
            let group = from.group.checked_sub(1)?;
            Some((group, self.spans[group].count))
        };
        let column = from.index % columns;
        match step {
            Step::Left => from.index.checked_sub(1).map(within).or_else(|| {
                let (group, count) = previous()?;
                let index = count - 1;
                Some(Spot { group, index })
            }),
            Step::Right if from.index + 1 < count => Some(within(from.index + 1)),
            Step::Right => next().map(|(group, _)| Spot { group, index: 0 }),
            Step::Up => from.index.checked_sub(columns).map(within).or_else(|| {
                let (group, count) = previous()?;
                let last_row = (count - 1) / columns * columns;
                let index = (last_row + column).min(count - 1);
                Some(Spot { group, index })
            }),
            Step::Down if from.index + columns < count => Some(within(from.index + columns)),
            Step::Down if from.index / columns < (count - 1) / columns => Some(within(count - 1)),
            Step::Down => next().map(|(group, count)| Spot {
                group,
                index: column.min(count - 1),
            }),
        }
    }
}

#[cfg(test)]
mod tests;
