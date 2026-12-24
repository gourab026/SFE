// SPDX-License-Identifier: MIT

//! The free space of the last days as a line.

use std::{cell::Cell, rc::Rc};

use gtk::{cairo, prelude::*};

use crate::{
    services::drive_summary::{Day, FREE_DAYS},
    ui::{accessibility, theme::Look},
};

const HEIGHT: i32 = 104;
const LINE_WIDTH: f64 = 2.0;
const DOT_RADIUS: f64 = 3.5;
/// The least the height stands for, as a share of the largest value, so that a drive
/// that barely changes does not look like one that does.
const LEAST_RANGE: f64 = 0.02;

/// Draws `points`, oldest first, and calls `point_at` with the one under the pointer.
pub(super) fn free_line(
    points: Vec<(Day, u64)>,
    description: &str,
    point_at: impl Fn(Option<(Day, u64)>) + 'static,
) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .content_height(HEIGHT)
        .hexpand(true)
        .accessible_role(gtk::AccessibleRole::Img)
        .build();
    area.add_css_class("overview-line");
    accessibility::set_label(&area, description);
    let points: Rc<[(Day, u64)]> = points.into();
    let marked = Rc::new(Cell::new(points.len() - 1));
    let (drawn, dot) = (points.clone(), marked.clone());
    area.set_draw_func(move |area, context, width, height| {
        let places = places(&drawn, (f64::from(width), f64::from(height)));
        draw(context, &places, dot.get(), area.color());
    });
    follow_pointer(&area, points, move |index, points| {
        marked.set(index.unwrap_or(points.len() - 1));
        point_at(index.map(|index| points[index]));
    });
    area
}

fn follow_pointer(
    area: &gtk::DrawingArea,
    points: Rc<[(Day, u64)]>,
    moved: impl Fn(Option<usize>, &[(Day, u64)]) + 'static,
) {
    let moved = Rc::new(moved);
    let motion = gtk::EventControllerMotion::new();
    let (shown, follow) = (points.clone(), moved.clone());
    motion.connect_motion(move |controller, x, _| {
        if let Some(area) = controller.widget() {
            let size = (f64::from(area.width()), f64::from(area.height()));
            let places = places(&shown, size);
            follow(closest(&places, x), &shown);
            area.queue_draw();
        }
    });
    motion.connect_leave(move |controller| {
        moved(None, &points);
        if let Some(area) = controller.widget() {
            area.queue_draw();
        }
    });
    area.add_controller(motion);
}

fn closest(places: &[(f64, f64)], x: f64) -> Option<usize> {
    let distance = |place: &(f64, f64)| (place.0 - x).abs();
    (0..places.len()).min_by(|a, b| distance(&places[*a]).total_cmp(&distance(&places[*b])))
}

/// Today is at the right edge; days without a record leave their room free.
fn places(points: &[(Day, u64)], (width, height): (f64, f64)) -> Vec<(f64, f64)> {
    let Some((today, _)) = points.last() else {
        return Vec::new();
    };
    let values = || points.iter().map(|(_, free)| *free as f64);
    let highest = values().fold(0.0, f64::max);
    let lowest = values().fold(f64::INFINITY, f64::min);
    let range = (highest - lowest).max(highest * LEAST_RANGE).max(1.0);
    let middle = f64::midpoint(highest, lowest);
    let (across, up) = (width - 2.0 * DOT_RADIUS, height - 2.0 * DOT_RADIUS);
    points
        .iter()
        .map(|(day, free)| {
            let ago = (today - day) as f64 / FREE_DAYS as f64;
            let above = (*free as f64 - middle) / range;
            (
                DOT_RADIUS + across * (1.0 - ago),
                DOT_RADIUS + up * (0.5 - above),
            )
        })
        .collect()
}

fn draw(context: &cairo::Context, places: &[(f64, f64)], marked: usize, color: gtk::gdk::RGBA) {
    context.set_source_rgba(
        f64::from(color.red()),
        f64::from(color.green()),
        f64::from(color.blue()),
        f64::from(color.alpha()),
    );
    let is_pixel = Look::active().is_some();
    if is_pixel {
        context.set_antialias(cairo::Antialias::None);
    } else {
        context.set_line_join(cairo::LineJoin::Round);
        context.set_line_cap(cairo::LineCap::Round);
    }
    context.set_line_width(LINE_WIDTH);
    for (x, y) in places {
        context.line_to(*x, *y);
    }
    let _ = context.stroke();
    let Some((x, y)) = places.get(marked) else {
        return;
    };
    if is_pixel {
        let side = 2.0 * DOT_RADIUS;
        context.rectangle(x - DOT_RADIUS, y - DOT_RADIUS, side, side);
    } else {
        context.arc(*x, *y, DOT_RADIUS, 0.0, std::f64::consts::TAU);
    }
    let _ = context.fill();
}
