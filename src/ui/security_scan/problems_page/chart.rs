// SPDX-License-Identifier: MIT

//! How many problems the scans of a branch found over time.

use gtk::{cairo, prelude::*};

use crate::{i18n::tr, ui::accessibility, util::localized_date};

use super::super::{widgets, work::Point};

const HEIGHT: i32 = 110;
const LINE_WIDTH: f64 = 2.0;
const DOT: f64 = 3.5;
/// Room for the numbers left of the lines.
const SCALE_WIDTH: f64 = 30.0;
const MARGIN: f64 = 10.0;

pub(super) fn chart(points: &[Point]) -> gtk::Widget {
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return empty();
    };
    if points.len() < 2 {
        return empty();
    }
    let content = gtk::Box::new(gtk::Orientation::Vertical, 4);
    let area = gtk::DrawingArea::builder()
        .content_height(HEIGHT)
        .hexpand(true)
        .accessible_role(gtk::AccessibleRole::Img)
        .build();
    area.add_css_class("security-chart");
    accessibility::set_label(&area, &summary(points));
    let drawn = points.to_vec();
    area.set_draw_func(move |area, context, width, height| {
        draw(area, context, &drawn, (f64::from(width), f64::from(height)));
    });
    content.append(&area);
    let dates = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let from = widgets::text(&day(first.time), "security-detail");
    from.set_hexpand(true);
    dates.append(&from);
    dates.append(&widgets::text(&day(last.time), "security-detail"));
    content.append(&dates);
    content.upcast()
}

fn empty() -> gtk::Widget {
    widgets::text(
        &tr("After the next scan you see here how the number changes."),
        "security-detail",
    )
    .upcast()
}

fn day(time: i64) -> String {
    gtk::glib::DateTime::from_unix_local(time)
        .map(|date| localized_date(&date, &tr("dates.older")))
        .unwrap_or_default()
}

fn summary(points: &[Point]) -> String {
    let counts = points.iter().map(|point| {
        rust_i18n::t!(
            "%{label}: %{value}",
            label = day(point.time),
            value = point.problems
        )
        .into_owned()
    });
    rust_i18n::t!(
        "%{label}: %{value}",
        label = tr("Problems per scan"),
        value = crate::i18n::list(counts)
    )
    .into_owned()
}

/// The next of 2, 5, 10, 20, 50 and so on.
fn scale(most: u32) -> u32 {
    let mut step = 1;
    loop {
        for factor in [2, 5, 10] {
            let top = factor * step;
            if top >= most || step >= u32::MAX / 100 {
                return top;
            }
        }
        step *= 10;
    }
}

/// Scans are spaced by when they ended, zero lies at the bottom.
fn positions(points: &[Point], top: u32, (width, height): (f64, f64)) -> Vec<(f64, f64)> {
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return Vec::new();
    };
    let span = (last.time - first.time).max(1) as f64;
    let (wide, high) = (width - SCALE_WIDTH - 2.0 * MARGIN, height - 2.0 * MARGIN);
    points
        .iter()
        .map(|point| {
            let along = (point.time - first.time) as f64 / span;
            let up = f64::from(point.problems) / f64::from(top.max(1));
            (
                SCALE_WIDTH + MARGIN + wide * along,
                height - MARGIN - high * up,
            )
        })
        .collect()
}

fn draw(area: &gtk::DrawingArea, context: &cairo::Context, points: &[Point], size: (f64, f64)) {
    let (width, height) = size;
    let most = points.iter().map(|point| point.problems).max();
    let top = scale(most.unwrap_or_default());
    let color = area.color();
    let paint = |alpha: f64| {
        context.set_source_rgba(
            color.red().into(),
            color.green().into(),
            color.blue().into(),
            alpha,
        );
    };
    context.set_line_width(1.0);
    for (value, y) in [(top, MARGIN), (0, height - MARGIN)] {
        paint(0.3);
        context.move_to(SCALE_WIDTH, y);
        context.line_to(width, y);
        let _ = context.stroke();
        paint(1.0);
        let layout = area.create_pango_layout(Some(&value.to_string()));
        let (_, text_height) = layout.pixel_size();
        context.move_to(0.0, y - f64::from(text_height) / 2.0);
        pangocairo::functions::show_layout(context, &layout);
    }
    let line = positions(points, top, size);
    let (Some(first), Some(last)) = (line.first(), line.last()) else {
        return;
    };
    context.new_path();
    for &(x, y) in &line {
        context.line_to(x, y);
    }
    context.set_line_width(LINE_WIDTH);
    paint(1.0);
    let _ = context.stroke_preserve();
    context.line_to(last.0, height - MARGIN);
    context.line_to(first.0, height - MARGIN);
    context.close_path();
    paint(0.1);
    let _ = context.fill();
    paint(1.0);
    context.arc(last.0, last.1, DOT, 0.0, std::f64::consts::TAU);
    let _ = context.fill();
}
