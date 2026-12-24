// SPDX-License-Identifier: MIT

use gtk::cairo;
use gtk::prelude::*;

use super::rate::SpeedHistory;
use crate::ui::theme::Look;

mod squares;

const HEIGHT: i32 = 40;
const LINE_WIDTH: f64 = 1.5;
/// Samples the width always spans, so the first few do not stretch across it.
const MIN_SPAN: usize = 40;

/// The recent speed as a curve, redrawn only when a new speed was measured. The speed label beside
/// it already tells assistive technology the same.
pub(super) fn speed_graph(history: SpeedHistory) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .content_height(HEIGHT)
        .hexpand(true)
        .visible(false)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    area.add_css_class("transfer-speed-graph");
    area.set_draw_func(move |area, context, width, height| {
        let speeds = history.speeds();
        if Look::active().is_some() {
            squares::draw(area, context, (width, height), speeds.iter().copied());
            return;
        }
        let points = curve_points(
            speeds.iter().copied(),
            (f64::from(width), f64::from(height)),
        );
        draw_curve(context, &points, f64::from(height), area.color());
    });
    area
}

/// Newest at the right edge, the fastest near the top.
fn curve_points(
    speeds: impl ExactSizeIterator<Item = f64> + Clone,
    (width, height): (f64, f64),
) -> Vec<(f64, f64)> {
    let count = speeds.len();
    let fastest = speeds.clone().fold(0.0, f64::max);
    if count < 2 || fastest <= 0.0 {
        return Vec::new();
    }
    let step = width / (count.max(MIN_SPAN) - 1) as f64;
    let usable = height - 2.0 * LINE_WIDTH;
    speeds
        .enumerate()
        .map(|(index, speed)| {
            let x = width - (count - 1 - index) as f64 * step;
            (x, height - LINE_WIDTH - usable * speed / fastest)
        })
        .collect()
}

fn draw_curve(context: &cairo::Context, points: &[(f64, f64)], height: f64, color: gtk::gdk::RGBA) {
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return;
    };
    let (red, green, blue) = (
        f64::from(color.red()),
        f64::from(color.green()),
        f64::from(color.blue()),
    );
    trace_curve(context, points);
    context.set_source_rgba(red, green, blue, f64::from(color.alpha()));
    context.set_line_width(LINE_WIDTH);
    let _ = context.stroke_preserve();
    context.line_to(last.0, height);
    context.line_to(first.0, height);
    context.close_path();
    context.set_source_rgba(red, green, blue, 0.16);
    let _ = context.fill();
}

fn trace_curve(context: &cairo::Context, points: &[(f64, f64)]) {
    context.move_to(points[0].0, points[0].1);
    for pair in points.windows(2) {
        let ((from_x, from_y), (to_x, to_y)) = (pair[0], pair[1]);
        let middle = f64::midpoint(from_x, to_x);
        context.curve_to(middle, from_y, middle, to_y, to_x, to_y);
    }
}

#[cfg(test)]
mod tests;
