// SPDX-License-Identifier: MIT

//! The speed graph of the pixel themes: one column of squares for each speed.

use gtk::{cairo, gdk, prelude::*};

use crate::{assets::pixel, ui::theme::ThemeManager};

/// The distance from one square to the next, and the gap between them.
const PITCH: f64 = 6.0;
const GAP: f64 = 2.0;
/// Strength of the squares below the top one of each column.
const BELOW_TOP: f64 = 0.45;

pub(super) fn draw(
    area: &gtk::DrawingArea,
    context: &cairo::Context,
    (width, height): (i32, i32),
    speeds: impl ExactSizeIterator<Item = f64> + Clone,
) {
    let scale = pixel::use_device_pixels(area, context);
    let pitch = (PITCH * scale).round();
    let gap = (GAP * scale).round().max(1.0);
    let fitting = |length: i32| ((f64::from(length) * scale + gap) / pitch) as usize;
    let (columns, rows) = (fitting(width), fitting(height));
    let color = area.color();
    let line =
        gdk::RGBA::parse(&ThemeManager::shared().appearance_tokens().border).unwrap_or(color);
    let square = |column: usize, row: usize, strength: f64| {
        context.set_source_rgba(
            f64::from(color.red()),
            f64::from(color.green()),
            f64::from(color.blue()),
            f64::from(color.alpha()) * strength,
        );
        let y = (rows - 1 - row) as f64 * pitch;
        context.rectangle(column as f64 * pitch, y, pitch - gap, pitch - gap);
        let _ = context.fill();
    };
    let heights = column_heights(speeds, columns, rows);
    let first = columns - heights.len();
    for (index, filled) in heights.into_iter().enumerate() {
        for row in 0..filled {
            let strength = if row + 1 == filled { 1.0 } else { BELOW_TOP };
            square(first + index, row, strength);
        }
        if filled == 0 {
            context.set_source_color(&line);
            let x = (first + index) as f64 * pitch + gap / 2.0;
            let y = (rows - 1) as f64 * pitch + gap / 2.0;
            context.rectangle(x.floor(), y.floor(), gap, gap);
            let _ = context.fill();
        }
    }
}

/// How many squares each of the newest speeds fills, oldest first; none only for a
/// standstill, which gets a dot.
pub(super) fn column_heights(
    speeds: impl ExactSizeIterator<Item = f64> + Clone,
    columns: usize,
    rows: usize,
) -> Vec<usize> {
    let shown = speeds.clone().skip(speeds.len().saturating_sub(columns));
    let fastest = shown.clone().fold(0.0, f64::max);
    if speeds.len() < 2 || fastest <= 0.0 {
        return Vec::new();
    }
    shown
        .map(
            |speed| match (speed / fastest * rows as f64).round() as usize {
                0 if speed > 0.0 => rows.min(1),
                filled => filled,
            },
        )
        .collect()
}
