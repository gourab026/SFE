// SPDX-License-Identifier: MIT

//! Drag a tab onto the files to show it beside the current tab: the half of
//! the window under the pointer lights up, and dropping there splits the view.

use std::rc::Rc;

use gtk::{gdk, glib, prelude::*};

use super::TabWindow;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

impl Side {
    /// The edge nearest the pointer, measured from the middle of the area.
    pub(super) fn at(x: f64, y: f64, width: f64, height: f64) -> Self {
        let across = x / width.max(1.0) - 0.5;
        let down = y / height.max(1.0) - 0.5;
        match (across.abs() >= down.abs(), across < 0.0, down < 0.0) {
            (true, true, _) => Self::Left,
            (true, false, _) => Self::Right,
            (false, _, true) => Self::Top,
            (false, _, false) => Self::Bottom,
        }
    }

    /// Where the highlight sits, and which way it is half the area.
    fn placement(self) -> (gtk::Align, gtk::Align, bool) {
        match self {
            Self::Left => (gtk::Align::Start, gtk::Align::Fill, true),
            Self::Right => (gtk::Align::End, gtk::Align::Fill, true),
            Self::Top => (gtk::Align::Fill, gtk::Align::Start, false),
            Self::Bottom => (gtk::Align::Fill, gtk::Align::End, false),
        }
    }

    fn orientation(self) -> gtk::Orientation {
        match self {
            Self::Left | Self::Right => gtk::Orientation::Horizontal,
            Self::Top | Self::Bottom => gtk::Orientation::Vertical,
        }
    }

    /// Whether the dropped tab takes the first half.
    fn leads(self) -> bool {
        matches!(self, Self::Left | Self::Top)
    }
}

impl TabWindow {
    pub(super) fn install_snap(self: &Rc<Self>) {
        let target = gtk::DropTarget::new(glib::Type::STRING, gdk::DragAction::MOVE);
        target.set_preload(true);
        let zone = gtk::Box::new(gtk::Orientation::Vertical, 0);
        zone.add_css_class("snap-zone");
        zone.set_can_target(false);
        let weak = Rc::downgrade(self);
        let shown = zone.clone();
        target.connect_motion(move |target, x, y| {
            let Some(state) = weak.upgrade() else {
                return gdk::DragAction::empty();
            };
            let side = state
                .snappable(target.value().as_ref())
                .map(|_| state.side_at(x, y));
            state.mark_snap(&shown, side);
            side.map_or(gdk::DragAction::empty(), |_| gdk::DragAction::MOVE)
        });
        let weak = Rc::downgrade(self);
        let shown = zone.clone();
        target.connect_leave(move |_| {
            if let Some(state) = weak.upgrade() {
                state.mark_snap(&shown, None);
            }
        });
        let weak = Rc::downgrade(self);
        target.connect_drop(move |_, value, x, y| {
            let Some(state) = weak.upgrade() else {
                return false;
            };
            state.mark_snap(&zone, None);
            let Some(dragged) = state.snappable(Some(value)) else {
                return false;
            };
            state.snap(dragged, state.side_at(x, y));
            true
        });
        self.stack.add_controller(target);
    }

    /// The dragged tab, when it is one of this window's and not the one in view.
    fn snappable(&self, value: Option<&glib::Value>) -> Option<u64> {
        let text = value?.get::<String>().ok()?;
        let id: u64 = text
            .strip_prefix(&format!("strata-tab-{}:", self.drag_token))?
            .parse()
            .ok()?;
        let known = self.tabs.borrow().iter().any(|tab| tab.id == id);
        (known && id != self.active.get()).then_some(id)
    }

    fn side_at(&self, x: f64, y: f64) -> Side {
        Side::at(
            x,
            y,
            f64::from(self.stack.width()),
            f64::from(self.stack.height()),
        )
    }

    /// Lays the highlight over the half of the tab in view that `side` names.
    fn mark_snap(&self, zone: &gtk::Box, side: Option<Side>) {
        let Some(side) = side else {
            if let Some(parent) = zone.parent().and_downcast::<gtk::Overlay>() {
                parent.remove_overlay(zone);
            }
            return;
        };
        let overlay = self.active_tab().content.overlay.clone();
        if zone.parent().as_ref() != Some(overlay.upcast_ref()) {
            if let Some(parent) = zone.parent().and_downcast::<gtk::Overlay>() {
                parent.remove_overlay(zone);
            }
            overlay.add_overlay(zone);
        }
        let (halign, valign, across) = side.placement();
        zone.set_halign(halign);
        zone.set_valign(valign);
        let (width, height) = (overlay.width(), overlay.height());
        if across {
            zone.set_size_request(width / 2, -1);
        } else {
            zone.set_size_request(-1, height / 2);
        }
    }

    /// Shows `dragged` on `side` of the tab in view, replacing any split.
    pub(super) fn snap(self: &Rc<Self>, dragged: u64, side: Side) {
        let active = self.active_tab();
        let Some(dragged) = self
            .tabs
            .borrow()
            .iter()
            .find(|tab| tab.id == dragged && tab.id != active.id)
            .cloned()
        else {
            return;
        };
        if self.split.borrow().is_some() {
            self.leave_split();
        }
        let (first, second) = if side.leads() {
            (&dragged, &active)
        } else {
            (&active, &dragged)
        };
        self.join_split(first, second, side.orientation());
        self.persist_session();
    }
}

#[cfg(test)]
mod tests;
