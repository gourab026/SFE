// SPDX-License-Identifier: MIT

//! Drag a folder out of the files onto an edge to open it beside the current one.
//! Only a narrow band takes it: anywhere else a drop still moves or copies.

use std::{cell::Cell, rc::Rc};

use gtk::{
    gdk, gio, glib,
    graphene::{Point, Rect},
    prelude::*,
};

use super::{
    TabWindow,
    panes::PaneLayout,
    snap::{Landing, Side},
};
use crate::{
    model::Location,
    ui::{
        browser::{
            DRAG_STARTED, DRAG_STARTED_GROUP, DragSnapshot, active_drag_snapshot,
            active_file_drag_source, dragged_files, is_entry_row,
        },
        scrolling::popover::pointer_position,
        window::pinned_drop,
    },
};

const BAND: f32 = 24.0;
/// Narrower, to stay clear of the icons a folder can be dropped on.
const LEFT_BAND: f32 = 10.0;

pub(super) struct EdgeDrop {
    overlay: gtk::Overlay,
    /// Lie over the edges while a folder is dragged, and are out of the pointer's way otherwise.
    bands: [(Side, gtk::Box); 4],
    zone: gtk::Box,
    /// The pointer has been off the edges, so a drag that starts on one is not taken at once.
    armed: Cell<bool>,
    pressed: Cell<Option<Point>>,
}

impl EdgeDrop {
    pub(super) fn around(stack: &gtk::Stack) -> Self {
        let overlay = gtk::Overlay::new();
        stack.add_css_class("snap-target");
        overlay.set_child(Some(stack));
        // The last one wins a corner.
        let bands = [Side::Top, Side::Bottom, Side::Left, Side::Right].map(|side| {
            let band = gtk::Box::builder()
                .halign(gtk::Align::Start)
                .valign(gtk::Align::Start)
                .can_target(false)
                .build();
            band.add_css_class("edge-drop-band");
            overlay.add_overlay(&band);
            (side, band)
        });
        let zone = gtk::Box::builder().can_target(false).build();
        zone.add_css_class("snap-zone");
        Self {
            overlay,
            bands,
            zone,
            armed: Cell::new(false),
            pressed: Cell::new(None),
        }
    }

    pub(super) fn widget(&self) -> &gtk::Overlay {
        &self.overlay
    }

    /// Readies the edges that `takes` before the pointer gets there: a quick drag that
    /// stops on an edge sends no further motion.
    fn offer(&self, area: &Rect, takes: impl Fn(Side) -> bool) {
        for (side, band) in &self.bands {
            let place = band_at(area, *side);
            band.set_margin_start(place.x() as i32);
            band.set_margin_top(place.y() as i32);
            band.set_size_request(place.width() as i32, place.height() as i32);
            band.set_can_target(takes(*side));
        }
    }

    fn withdraw(&self) {
        for (_, band) in &self.bands {
            band.set_can_target(false);
        }
    }

    fn side_under_pointer(&self) -> Option<Side> {
        let overlay = self.overlay.upcast_ref::<gtk::Widget>();
        let pointer = overlay.display().default_seat()?.pointer()?;
        let (surface, ..) = pointer.surface_at_position();
        // Another window may lie over this one.
        if surface != overlay.native()?.surface() {
            return None;
        }
        let point = pointer_position(overlay)?;
        self.bands
            .iter()
            .rev()
            .filter(|(_, band)| band.can_target())
            .find(|(_, band)| {
                band.compute_bounds(overlay)
                    .is_some_and(|area| area.contains_point(&point))
            })
            .map(|(side, _)| *side)
    }

    fn end(&self) {
        self.armed.set(false);
        self.withdraw();
    }
}

fn band_at(area: &Rect, side: Side) -> Rect {
    let (x, y, width, height) = (area.x(), area.y(), area.width(), area.height());
    match side {
        Side::Left => Rect::new(x, y, LEFT_BAND, height),
        Side::Right => Rect::new(x + width - BAND, y, BAND, height),
        Side::Top => Rect::new(x, y, width, BAND),
        Side::Bottom => Rect::new(x, y + height - BAND, width, BAND),
    }
}

fn is_off_the_edges(area: &Rect, point: &Point) -> bool {
    area.inset_r(BAND, BAND).contains_point(point)
}

/// The point of the band on `side` that is level with `point`.
fn level_with(area: &Rect, side: Side, point: &Point) -> Point {
    let center = band_at(area, side).center();
    match side {
        Side::Left | Side::Right => Point::new(
            center.x(),
            point.y().clamp(area.y(), area.y() + area.height() - 1.0),
        ),
        Side::Top | Side::Bottom => Point::new(
            point.x().clamp(area.x(), area.x() + area.width() - 1.0),
            center.y(),
        ),
    }
}

fn can_scroll_towards(scroller: &gtk::ScrolledWindow, side: Side) -> bool {
    let adjustment = match side {
        Side::Left | Side::Right => scroller.hadjustment(),
        Side::Top | Side::Bottom => scroller.vadjustment(),
    };
    if side.leads() {
        adjustment.value() > adjustment.lower() + 1.0
    } else {
        adjustment.value() + adjustment.page_size() < adjustment.upper() - 1.0
    }
}

fn dragged_folder(drop: &gdk::Drop) -> Option<Location> {
    single_folder(&active_drag_snapshot(drop)?)
}

fn single_folder(files: &DragSnapshot) -> Option<Location> {
    match files.folders.as_deref()? {
        [(folder, _)] => Some(folder.clone()),
        _ => None,
    }
}

fn opens_in_tab(drop: &gdk::Drop) -> bool {
    pinned_drop::dragged_location(drop).is_some()
        || active_drag_snapshot(drop)
            .and_then(|snapshot| snapshot.folders)
            .is_some_and(|folders| !folders.is_empty())
}

impl TabWindow {
    pub(super) fn install_edge_drop(self: &Rc<Self>) {
        self.watch_folder_drags();
        self.watch_drag_starts();
        for (side, band) in &self.edges.bands {
            band.add_controller(self.edge_target(*side));
        }
    }

    fn edge_target(self: &Rc<Self>, side: Side) -> gtk::DropTarget {
        let target = gtk::DropTarget::new(
            gdk::FileList::static_type(),
            gdk::DragAction::COPY | gdk::DragAction::MOVE,
        );
        target.connect_accept(|_, drop| dragged_folder(drop).is_some());
        let weak = Rc::downgrade(self);
        let mark = move |target: &gtk::DropTarget, _: f64, _: f64| {
            let Some(state) = weak.upgrade() else {
                return gdk::DragAction::empty();
            };
            let landing = Landing::on(&state.active_tab(), Some(side));
            state.mark_snap(&state.edges.zone, Some(&landing));
            let copies = target
                .current_drop()
                .is_some_and(|drop| drop.actions().contains(gdk::DragAction::COPY));
            if copies {
                gdk::DragAction::COPY
            } else {
                gdk::DragAction::MOVE
            }
        };
        target.connect_enter(mark.clone());
        target.connect_motion(mark);
        let weak = Rc::downgrade(self);
        target.connect_leave(move |_| {
            if let Some(state) = weak.upgrade() {
                state.mark_snap(&state.edges.zone, None);
            }
        });
        let weak = Rc::downgrade(self);
        target.connect_drop(move |target, _, _, _| {
            let Some(state) = weak.upgrade() else {
                return false;
            };
            state.mark_snap(&state.edges.zone, None);
            state.edges.end();
            let Some(drop) = target.current_drop() else {
                return false;
            };
            let Some(folder) = dragged_folder(&drop) else {
                return false;
            };
            state.once_dropped(&drop, move |state| {
                state.open_beside(&folder, side, state.active.get())
            })
        });
        target
    }

    fn watch_folder_drags(self: &Rc<Self>) {
        let motion = gtk::DropControllerMotion::new();
        motion.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        motion.connect_enter(move |motion, x, y| {
            let (Some(state), Some(drop)) = (weak.upgrade(), motion.drop()) else {
                return;
            };
            state.show_new_tab_drop(!state.blocked() && opens_in_tab(&drop));
            state.follow_folder(&drop, &Point::new(x as f32, y as f32));
        });
        let weak = Rc::downgrade(self);
        motion.connect_motion(move |motion, x, y| {
            if let (Some(state), Some(drop)) = (weak.upgrade(), motion.drop()) {
                state.follow_folder(&drop, &Point::new(x as f32, y as f32));
            }
        });
        let weak = Rc::downgrade(self);
        motion.connect_leave(move |_| {
            if let Some(state) = weak.upgrade() {
                state.show_new_tab_drop(false);
                state.edges.end();
            }
        });
        self.edges.overlay.add_controller(motion);
    }

    /// A flick can reach an edge before the window hears of the drag, so the edges are
    /// readied when it starts.
    fn watch_drag_starts(self: &Rc<Self>) {
        let press = gtk::GestureClick::new();
        press.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        press.connect_pressed(move |_, _, x, y| {
            if let Some(state) = weak.upgrade() {
                let point = Point::new(x as f32, y as f32);
                state.edges.pressed.set(Some(point));
            }
        });
        self.edges.overlay.add_controller(press);

        let started = gio::SimpleAction::new(DRAG_STARTED, None);
        let weak = Rc::downgrade(self);
        started.connect_activate(move |_, _| {
            if let Some(state) = weak.upgrade() {
                state.drag_started();
            }
        });
        let group = gio::SimpleActionGroup::new();
        group.add_action(&started);
        self.edges
            .overlay
            .insert_action_group(DRAG_STARTED_GROUP, Some(&group));
    }

    fn drag_started(self: &Rc<Self>) {
        let (Some(drag), Some(point)) = (
            active_file_drag_source().and_then(|source| source.drag()),
            self.edges.pressed.get(),
        ) else {
            return;
        };
        let Some(folder) = dragged_files(&drag).as_ref().and_then(single_folder) else {
            return;
        };
        // Without this a drag that ends before it is heard of leaves the bands in the way.
        let weak = Rc::downgrade(self);
        drag.connect_dnd_finished(move |_| {
            if let Some(state) = weak.upgrade() {
                state.edges.end();
            }
        });
        let weak = Rc::downgrade(self);
        drag.connect_cancel(move |_, reason| {
            if let Some(state) = weak.upgrade() {
                state.drag_cancelled(&folder, reason);
            }
        });
        self.ready_edges(&point);
    }

    /// A pointer that stopped on an edge before the drag began sends no motion, so
    /// letting go there reaches no drop target.
    fn drag_cancelled(self: &Rc<Self>, folder: &Location, reason: gdk::DragCancelReason) {
        let side = (reason == gdk::DragCancelReason::NoTarget)
            .then(|| self.edges.side_under_pointer())
            .flatten();
        self.edges.end();
        let Some(side) = side else {
            return;
        };
        let (weak, folder) = (Rc::downgrade(self), folder.clone());
        glib::idle_add_local_once(move || {
            if let Some(state) = weak.upgrade() {
                state.open_beside(&folder, side, state.active.get());
            }
        });
    }

    fn follow_folder(&self, drop: &gdk::Drop, point: &Point) {
        if dragged_folder(drop).is_none() {
            return self.edges.withdraw();
        }
        self.ready_edges(point);
    }

    fn ready_edges(&self, point: &Point) {
        if self.layout() == PaneLayout::Four || self.blocked() {
            return self.edges.withdraw();
        }
        let Some(area) = self.files_area() else {
            return self.edges.withdraw();
        };
        if is_off_the_edges(&area, point) {
            self.edges.armed.set(true);
        }
        if self.edges.armed.get() {
            self.edges.offer(&area, |side| {
                !self.files_use_edge(side, &level_with(&area, side, point))
            });
        }
    }

    /// Holding files at an edge scrolls a listing that has more that way, and an item
    /// at the top or bottom takes drops itself.
    fn files_use_edge(&self, side: Side, point: &Point) -> bool {
        let picked = self.stack.pick(
            f64::from(point.x()),
            f64::from(point.y()),
            gtk::PickFlags::DEFAULT,
        );
        std::iter::successors(picked, |widget| widget.parent())
            .take_while(|widget| widget != self.stack.upcast_ref::<gtk::Widget>())
            .any(|widget| {
                let on_item = matches!(side, Side::Top | Side::Bottom) && is_entry_row(&widget);
                on_item
                    || widget
                        .downcast_ref::<gtk::ScrolledWindow>()
                        .is_some_and(|scroller| can_scroll_towards(scroller, side))
            })
    }

    /// The files of every pane in view, out to the right edge of the window.
    pub(super) fn files_area(&self) -> Option<Rect> {
        let files = self
            .tabs
            .borrow()
            .iter()
            .map(|tab| tab.content.browser.widget())
            .filter(|files| files.is_mapped())
            .filter_map(|files| files.compute_bounds(&self.stack))
            .reduce(|all, files| all.union(&files))?;
        let width = self.stack.width() as f32 - files.x();
        Some(Rect::new(files.x(), files.y(), width, files.height()))
    }

    fn show_new_tab_drop(&self, ready: bool) {
        for tab in self.tabs.borrow().iter() {
            let header = &tab.content.header;
            for button in [
                header.new_tab.upcast_ref::<gtk::Widget>(),
                header.new.upcast_ref(),
            ] {
                if ready {
                    button.add_css_class("tab-drop-ready");
                } else {
                    button.remove_css_class("tab-drop-ready");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
