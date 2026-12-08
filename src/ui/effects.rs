// SPDX-License-Identifier: MIT

//! Optional decorative effects, both off by default: a short glitch on the
//! folder name when a folder opens, and particles drifting behind the sidebar.
//! Neither runs while motion is reduced, and neither touches the file list.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use particles::Layer;

use gtk::{glib, prelude::*};

/// How long one glitch lasts, and the shortest gap between two, so it never
/// comes near three flashes a second.
const GLITCH_MICROS: i64 = 240_000;
const GLITCH_GAP_MICROS: i64 = 1_000_000;
const GLITCH_FRAME_MICROS: i64 = 40_000;
const GLITCH_CLASSES: [&str; 3] = ["glitch-1", "glitch-2", "glitch-3"];

const PARTICLES_CLASS: &str = "with-particles";

thread_local! {
    static GLITCH: Cell<bool> = const { Cell::new(false) };
    static PARTICLES: Cell<bool> = const { Cell::new(false) };
    static LAST_GLITCH: Cell<Option<i64>> = const { Cell::new(None) };
    static LAYERS: RefCell<Vec<Rc<Layer>>> = const { RefCell::new(Vec::new()) };
}

mod particles;

pub(super) fn set_glitch(enabled: bool) {
    GLITCH.set(enabled);
}

pub(super) fn set_particles(enabled: bool) {
    PARTICLES.set(enabled);
    sync_layers();
}

/// Starts or stops every particle layer, as after a motion setting changes.
pub(super) fn sync_layers() {
    let layers = LAYERS.with_borrow_mut(|layers| {
        layers.retain(|layer| layer.is_alive());
        layers.clone()
    });
    for layer in layers {
        layer.sync();
    }
}

fn glitch_allowed(now: i64, last: Option<i64>) -> bool {
    last.is_none_or(|last| now - last >= GLITCH_GAP_MICROS)
}

/// The class for a moment of the glitch, or `None` once it is over.
fn glitch_class(elapsed: i64) -> Option<&'static str> {
    if !(0..GLITCH_MICROS).contains(&elapsed) {
        return None;
    }
    let frame = usize::try_from(elapsed / GLITCH_FRAME_MICROS).unwrap_or(0);
    Some(GLITCH_CLASSES[frame % GLITCH_CLASSES.len()])
}

/// Plays the glitch on `widget` once, if it is on and the last one was at
/// least a second ago.
pub(super) fn glitch(widget: &impl IsA<gtk::Widget>) {
    let now = glib::monotonic_time();
    if !GLITCH.get()
        || !super::motion::animations_enabled()
        || !glitch_allowed(now, LAST_GLITCH.get())
    {
        return;
    }
    LAST_GLITCH.set(Some(now));
    let start = Cell::new(None::<i64>);
    widget.add_tick_callback(move |widget, clock| {
        let frame = clock.frame_time();
        let begun = start.get().unwrap_or(frame);
        start.set(Some(begun));
        let elapsed = frame - begun;
        for class in GLITCH_CLASSES {
            widget.remove_css_class(class);
        }
        match glitch_class(elapsed) {
            Some(class) => {
                widget.add_css_class(class);
                glib::ControlFlow::Continue
            }
            None => glib::ControlFlow::Break,
        }
    });
}

/// A layer of drifting particles to place under the sidebar's items. `host`
/// is the widget whose background shows through while particles are on.
pub(super) fn particle_layer(host: &impl IsA<gtk::Widget>) -> gtk::DrawingArea {
    let (layer, area) = Layer::new(host.upcast_ref());
    LAYERS.with_borrow_mut(|layers| layers.push(layer.clone()));
    layer.sync();
    area
}

fn particles_on() -> bool {
    PARTICLES.get()
}

#[cfg(test)]
mod tests;
