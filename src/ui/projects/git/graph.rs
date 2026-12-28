// SPDX-License-Identifier: MIT

//! Draws the lines that join commits beside their rows.

use gtk::prelude::*;

use crate::services::git::GraphRow;

const HEIGHT: i32 = 30;
const LANE_WIDTH: f64 = 18.0;
const FIRST_LANE: f64 = 12.0;
const DOT: f64 = 4.0;
const LINE: f64 = 2.0;
/// Lanes further right are left out, so the messages keep their room.
const MOST_LANES: usize = 6;
const COLOURS: [&str; 5] = [
    "strata_accent",
    "strata_tag_purple",
    "strata_tag_green",
    "strata_tag_yellow",
    "strata_tag_orange",
];

/// The room for all lanes of these rows.
pub(super) fn width_of(rows: &[GraphRow]) -> i32 {
    let lanes = rows.iter().flat_map(|row| {
        let ends = row.above.iter().chain(&row.below);
        ends.flat_map(|(from, to)| [*from, *to]).chain([row.lane])
    });
    let last = lanes.max().unwrap_or(0).clamp(1, MOST_LANES - 1);
    (FIRST_LANE * 2.0 + LANE_WIDTH * last as f64) as i32
}

pub(super) fn cell(row: GraphRow, width: i32) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .content_width(width)
        .content_height(HEIGHT)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    area.set_draw_func(move |area, context, _, height| {
        if let Err(error) = draw(area, context, &row, f64::from(height)) {
            tracing::debug!(%error, "the lines of a commit could not be drawn");
        }
    });
    area
}

fn draw(
    area: &gtk::DrawingArea,
    context: &gtk::cairo::Context,
    row: &GraphRow,
    height: f64,
) -> Result<(), gtk::cairo::Error> {
    let middle = height / 2.0;
    context.set_line_width(LINE);
    // A line that bends has the colour of the lane it does not share with the dot.
    for (from, to) in row.above.iter().filter(|line| is_shown(line)) {
        set_colour(area, context, if *to == row.lane { *from } else { *to });
        join(context, (x_of(*from), 0.0), (x_of(*to), middle));
        context.stroke()?;
    }
    for (from, to) in row.below.iter().filter(|line| is_shown(line)) {
        set_colour(area, context, if *from == row.lane { *to } else { *from });
        join(context, (x_of(*from), middle), (x_of(*to), height));
        context.stroke()?;
    }
    if row.lane < MOST_LANES {
        set_colour(area, context, row.lane);
        context.arc(x_of(row.lane), middle, DOT, 0.0, std::f64::consts::TAU);
        context.fill()?;
    }
    Ok(())
}

fn is_shown((from, to): &(usize, usize)) -> bool {
    from.max(to) < &MOST_LANES
}

fn x_of(lane: usize) -> f64 {
    FIRST_LANE + LANE_WIDTH * lane as f64
}

/// Straight down in one lane, a bend between two.
fn join(context: &gtk::cairo::Context, from: (f64, f64), to: (f64, f64)) {
    let middle = f64::midpoint(from.1, to.1);
    context.move_to(from.0, from.1);
    context.curve_to(from.0, middle, to.0, middle, to.0, to.1);
}

#[expect(
    deprecated,
    reason = "GTK exposes named theme colors through StyleContext"
)]
fn set_colour(area: &gtk::DrawingArea, context: &gtk::cairo::Context, lane: usize) {
    let name = COLOURS[lane % COLOURS.len()];
    let colour = area.style_context().lookup_color(name);
    let colour = colour.unwrap_or_else(|| area.color());
    context.set_source_rgba(
        f64::from(colour.red()),
        f64::from(colour.green()),
        f64::from(colour.blue()),
        f64::from(colour.alpha()),
    );
}
