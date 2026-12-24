// SPDX-License-Identifier: MIT

//! Which tabs share the window and where each one sits. Panes are listed in
//! reading order: top left, top right, bottom left, bottom right.

use crate::assets::icons;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::ui::window::composition) enum PaneLayout {
    One,
    SideBySide,
    Stacked,
    Four,
}

/// A pane of a four-pane window is never offered less than this, in logical pixels.
const PANE_WIDTH: f64 = 320.0;
const PANE_HEIGHT: f64 = 200.0;

impl PaneLayout {
    pub(in crate::ui::window::composition) const ALL: [Self; 4] =
        [Self::One, Self::SideBySide, Self::Stacked, Self::Four];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::One => "One",
            Self::SideBySide => "Two, side by side",
            Self::Stacked => "Two, stacked",
            Self::Four => "Four",
        }
    }

    pub(super) fn icon(self) -> &'static str {
        match self {
            Self::One => icons::SQUARE,
            Self::SideBySide => icons::COLUMNS_2,
            Self::Stacked => icons::ROWS_2,
            Self::Four => icons::GRID_2X2,
        }
    }

    /// Where the pane at `index` sits, as menus name it.
    pub(super) fn place(self, index: usize) -> &'static str {
        match (self, index) {
            (Self::SideBySide, 0) => "left",
            (Self::SideBySide, _) => "right",
            (Self::Stacked, 0) => "top",
            (Self::Stacked, _) => "bottom",
            (_, 0) => "top left",
            (_, 1) => "top right",
            (_, 2) => "bottom left",
            _ => "bottom right",
        }
    }

    /// The pane at the bottom left, which carries the window's one shortcut hint.
    pub(super) fn hint_pane(self) -> usize {
        match self {
            Self::One | Self::SideBySide => 0,
            Self::Stacked => 1,
            Self::Four => 2,
        }
    }
}

pub(super) fn fits_four(width: i32, height: i32, scale: f64) -> bool {
    f64::from(width) >= 2.0 * PANE_WIDTH * scale && f64::from(height) >= 2.0 * PANE_HEIGHT * scale
}

/// The tabs that join `shown` to make four: the ones after it in the tab row,
/// then the ones before it.
pub(super) fn joining(open: &[u64], shown: &[u64]) -> Vec<u64> {
    let after = shown
        .iter()
        .filter_map(|id| open.iter().position(|tab| tab == id))
        .max()
        .map_or(0, |last| last + 1);
    open[after..]
        .iter()
        .chain(&open[..after])
        .copied()
        .filter(|id| !shown.contains(id))
        .take(4_usize.saturating_sub(shown.len()))
        .collect()
}

/// Four panes in which the ones already shown keep their place.
pub(super) fn grown(layout: PaneLayout, shown: &[u64], joining: &[u64]) -> Vec<u64> {
    let mut panes: Vec<_> = shown.iter().chain(joining).copied().collect();
    if layout == PaneLayout::Stacked && panes.len() == 4 {
        panes.swap(1, 2);
    }
    panes
}

/// The two of four panes that stay for `layout`: the active one and its neighbour.
pub(super) fn narrowed(panes: &[u64], active: u64, layout: PaneLayout) -> Vec<u64> {
    let index = panes.iter().position(|id| *id == active).unwrap_or(0);
    let pair = if layout == PaneLayout::Stacked {
        [index % 2, index % 2 + 2]
    } else {
        [index / 2 * 2, index / 2 * 2 + 1]
    };
    pair.iter()
        .filter_map(|index| panes.get(*index).copied())
        .collect()
}

/// The panes once `dragged` lands on `target`; two panes in view trade places.
pub(super) fn placed(panes: &[u64], dragged: u64, target: u64) -> Vec<u64> {
    panes
        .iter()
        .map(|id| match *id {
            id if id == target => dragged,
            id if id == dragged => target,
            id => id,
        })
        .collect()
}

pub(super) struct Remaining {
    pub(super) layout: PaneLayout,
    pub(super) panes: Vec<u64>,
    /// The pane that takes over when the closed one was active.
    pub(super) next: u64,
}

/// What stays of four panes when one of their tabs closes: the row or column it was not in.
pub(super) fn without(panes: &[u64], closed: u64, active: u64) -> Option<Remaining> {
    if panes.len() != 4 {
        return None;
    }
    let index = panes.iter().position(|id| *id == closed)?;
    let below_or_above = panes[index ^ 2];
    let keeps_active = narrowed(panes, below_or_above, PaneLayout::SideBySide);
    let (layout, panes) = if active == closed || keeps_active.contains(&active) {
        (PaneLayout::SideBySide, keeps_active)
    } else {
        (
            PaneLayout::Stacked,
            narrowed(panes, active, PaneLayout::Stacked),
        )
    };
    let next = if active == closed {
        below_or_above
    } else {
        active
    };
    Some(Remaining {
        layout,
        panes,
        next,
    })
}

#[cfg(test)]
mod tests;
