// SPDX-License-Identifier: MIT

//! Two-finger sideways swipes on a touchpad go back and forward, once whatever is
//! under the pointer has nothing left to scroll that way.

use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

use gtk::{gdk, glib, prelude::*};

use super::ViewState;
use crate::ui::{preferences::PreferenceManager, scrolling::popover::pointer_position};

/// Without an end from the touchpad, a pause this long ends the swipe.
const PAUSE: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Turn {
    Back,
    Forward,
}

impl Turn {
    fn of(dx: f64) -> Self {
        if dx < 0.0 { Self::Back } else { Self::Forward }
    }
}

/// One uninterrupted two-finger movement.
#[derive(Default)]
struct Swipe {
    dx: f64,
    dy: f64,
    last: Option<Instant>,
    /// Decided when the movement first goes sideways, and kept until it ends, so
    /// that scrolling to the edge does not turn into going back.
    allowed: Option<bool>,
    fired: bool,
}

impl Swipe {
    /// Adds a movement and returns the turn it completes, once per swipe.
    fn add(
        &mut self,
        (dx, dy): (f64, f64),
        distance: f64,
        now: Instant,
        at_edge: impl FnOnce(Turn) -> bool,
    ) -> Option<Turn> {
        if self
            .last
            .is_some_and(|last| now.duration_since(last) > PAUSE)
        {
            *self = Self::default();
        }
        self.last = Some(now);
        self.dx += dx;
        self.dy += dy;
        if self.fired || self.dx.abs() <= self.dy.abs() * 2.0 {
            return None;
        }
        let turn = Turn::of(self.dx);
        let allowed = *self.allowed.get_or_insert_with(|| at_edge(turn));
        if !allowed || self.dx.abs() < distance {
            return None;
        }
        self.fired = true;
        Some(turn)
    }
}

/// How far fingers must go, in the unit the event uses; `None` for a mouse wheel.
fn swipe_distance(controller: &gtk::EventControllerScroll) -> Option<f64> {
    match controller.unit() {
        gdk::ScrollUnit::Surface => Some(150.0),
        // X11 reports touchpads in wheel steps too, and names the pointer as their
        // device. Only the direction of a wheel is a fixed one.
        _ => controller
            .current_event()
            .and_then(|event| event.downcast::<gdk::ScrollEvent>().ok())
            .is_some_and(|event| event.direction() == gdk::ScrollDirection::Smooth)
            .then_some(8.0),
    }
}

/// Whether nothing under the pointer can still scroll towards `turn`.
fn at_edge(root: &gtk::Widget, turn: Turn) -> bool {
    let mut widget = pointer_position(root)
        .and_then(|point| root.pick(point.x().into(), point.y().into(), gtk::PickFlags::DEFAULT));
    while let Some(current) = widget.filter(|widget| widget != root) {
        if let Some(scroll) = current.downcast_ref::<gtk::ScrolledWindow>()
            && can_scroll(&scroll.hadjustment(), turn)
        {
            return false;
        }
        widget = current.parent();
    }
    true
}

fn can_scroll(adjustment: &gtk::Adjustment, turn: Turn) -> bool {
    let end = adjustment.upper() - adjustment.page_size();
    match turn {
        Turn::Back => adjustment.value() > adjustment.lower() + 1.0,
        Turn::Forward => adjustment.value() < end - 1.0,
    }
}

pub(super) fn install(state: &Rc<ViewState>) {
    let controller = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::BOTH_AXES);
    controller.set_propagation_phase(gtk::PropagationPhase::Capture);
    let swipe = Rc::new(RefCell::new(Swipe::default()));
    for connect in [
        gtk::EventControllerScroll::connect_scroll_begin,
        gtk::EventControllerScroll::connect_scroll_end,
    ] {
        let swipe = swipe.clone();
        connect(
            &controller,
            Box::new(move |_: &_| {
                swipe.replace(Swipe::default());
            }),
        );
    }
    let weak = Rc::downgrade(state);
    controller.connect_scroll(move |controller, dx, dy| {
        let Some(state) = weak.upgrade() else {
            return glib::Propagation::Proceed;
        };
        let modified = !controller.current_event_state().is_empty();
        let distance = swipe_distance(controller)
            .filter(|_| !modified && PreferenceManager::shared().swipe_navigation());
        let Some(distance) = distance else {
            return glib::Propagation::Proceed;
        };
        let turn = swipe
            .borrow_mut()
            .add((dx, dy), distance, Instant::now(), |turn| {
                at_edge(state.overlay.upcast_ref(), turn)
            });
        match turn {
            Some(Turn::Back) => state.browser.back(),
            Some(Turn::Forward) => state.browser.forward(),
            None => return glib::Propagation::Proceed,
        }
        glib::Propagation::Stop
    });
    state.overlay.add_controller(controller);
}

#[cfg(test)]
mod tests;
