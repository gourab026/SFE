// SPDX-License-Identifier: MIT

//! Progress and usage bars of the pixel themes: a row of whole blocks, drawn over the
//! ordinary bar, which keeps the size and still speaks to assistive technology.

use gtk::{cairo, gdk, glib, prelude::*};

use super::theme::{Look, ThemeManager};
use crate::assets::pixel;

/// The distance from one block to the next, and the gap between them.
const PITCH: f64 = 8.0;
const GAP: f64 = 2.0;
/// How many blocks move along a bar whose total is unknown, and how long each step takes.
const MOVING_BLOCKS: usize = 4;
const STEP_MICROSECONDS: i64 = 120_000;
const PULSING: &str = "pulsing";

/// Wraps a level or progress bar for the place it is shown in. The bar stays the widget
/// to update; its visibility also decides over the wrapper's.
pub(super) fn with_blocks(bar: &impl IsA<gtk::Widget>) -> gtk::Overlay {
    let bar = bar.upcast_ref::<gtk::Widget>();
    let blocks = gtk::DrawingArea::builder()
        .can_target(false)
        .accessible_role(gtk::AccessibleRole::Presentation)
        .build();
    blocks.add_css_class("block-bar");
    let weak_bar = bar.downgrade();
    blocks.set_draw_func(move |blocks, context, width, height| {
        if Look::active().is_none() {
            return;
        }
        if let Some(bar) = weak_bar.upgrade() {
            draw_blocks(blocks, context, (width, height), share(&bar));
        }
    });
    for property in ["value", "fraction"] {
        if bar.find_property(property).is_none() {
            continue;
        }
        let blocks = blocks.downgrade();
        bar.connect_notify_local(Some(property), move |_, _| {
            if let Some(blocks) = blocks.upgrade() {
                blocks.remove_css_class(PULSING);
                blocks.queue_draw();
            }
        });
    }
    let overlay = gtk::Overlay::builder()
        .child(bar)
        .hexpand(bar.hexpands())
        .valign(bar.valign())
        .build();
    overlay.add_overlay(&blocks);
    bar.bind_property("visible", &overlay, "visible")
        .sync_create()
        .build();
    overlay
}

/// Moves a bar whose total is unknown. `ProgressBar::pulse` itself tells nobody.
pub(super) fn pulse(bar: &gtk::ProgressBar) {
    bar.pulse();
    if let Some(blocks) = bar
        .next_sibling()
        .filter(|next| next.has_css_class("block-bar"))
    {
        blocks.add_css_class(PULSING);
        blocks.queue_draw();
    }
}

fn share(bar: &gtk::Widget) -> f64 {
    if let Some(bar) = bar.downcast_ref::<gtk::LevelBar>() {
        return bar.value();
    }
    bar.downcast_ref::<gtk::ProgressBar>()
        .map_or(0.0, gtk::ProgressBar::fraction)
}

/// Whole blocks only, and at least one for anything above zero.
fn filled_blocks(total: usize, share: f64) -> usize {
    if share <= 0.0 {
        return 0;
    }
    ((total as f64 * share).round() as usize).clamp(1, total.max(1))
}

fn is_moving_block(index: usize, total: usize, microseconds: i64) -> bool {
    let start = (microseconds / STEP_MICROSECONDS) as usize % total;
    (index + total - start) % total < MOVING_BLOCKS
}

fn draw_blocks(
    blocks: &gtk::DrawingArea,
    context: &cairo::Context,
    (width, height): (i32, i32),
    share: f64,
) {
    let scale = pixel::use_device_pixels(blocks, context);
    let pitch = (PITCH * scale).round();
    let gap = (GAP * scale).round().max(1.0);
    let height = (f64::from(height) * scale).floor();
    let total = ((f64::from(width) * scale + gap) / pitch) as usize;
    if total == 0 {
        return;
    }
    let filled = filled_blocks(total, share);
    let now = glib::monotonic_time();
    let moving = blocks.has_css_class(PULSING);
    let empty = gdk::RGBA::parse(&ThemeManager::shared().appearance_tokens().border)
        .unwrap_or_else(|_| blocks.color());
    for index in 0..total {
        let x = index as f64 * pitch;
        let is_filled = if moving {
            is_moving_block(index, total, now)
        } else {
            index < filled
        };
        if is_filled {
            context.set_source_color(&blocks.color());
            context.rectangle(x, 0.0, pitch - gap, height);
        } else {
            context.set_source_color(&empty);
            let center = ((height - gap) / 2.0).floor();
            context.rectangle(x + gap, center, gap, gap);
        }
        let _ = context.fill();
    }
}

#[cfg(test)]
mod tests;
