// SPDX-License-Identifier: MIT

//! Drag a tab onto the files to show it beside the current tab: the half of
//! the window under the pointer lights up, and dropping there splits the view.
//! With four panes the one under the pointer lights up and takes the tab.

use std::rc::Rc;

use gtk::{gdk, glib, prelude::*};

use super::{
    TabWindow,
    panes::{self, PaneLayout},
};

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

    fn layout(self) -> PaneLayout {
        match self {
            Self::Left | Self::Right => PaneLayout::SideBySide,
            Self::Top | Self::Bottom => PaneLayout::Stacked,
        }
    }

    /// Whether the dropped tab takes the first half.
    fn leads(self) -> bool {
        matches!(self, Self::Left | Self::Top)
    }
}

/// Where a dragged tab would land.
enum Landing {
    Half(Side),
    Pane { id: u64, area: gtk::Overlay },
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
            let landing = state
                .snappable(target.value().as_ref())
                .and_then(|dragged| state.landing(dragged, x, y));
            state.mark_snap(&shown, landing.as_ref());
            landing.map_or(gdk::DragAction::empty(), |_| gdk::DragAction::MOVE)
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
            match state.landing(dragged, x, y) {
                Some(Landing::Half(side)) => state.snap(dragged, side),
                Some(Landing::Pane { id, .. }) => state.place_in_pane(dragged, id),
                None => return false,
            }
            true
        });
        self.stack.add_controller(target);
    }

    /// The dragged tab, when it is one of this window's and could go elsewhere.
    fn snappable(&self, value: Option<&glib::Value>) -> Option<u64> {
        let text = value?.get::<String>().ok()?;
        let id: u64 = text
            .strip_prefix(&format!("strata-tab-{}:", self.drag_token))?
            .parse()
            .ok()?;
        let known = self.tabs.borrow().iter().any(|tab| tab.id == id);
        let movable = id != self.active.get() || self.layout() == PaneLayout::Four;
        (known && movable).then_some(id)
    }

    fn landing(&self, dragged: u64, x: f64, y: f64) -> Option<Landing> {
        if self.layout() != PaneLayout::Four {
            return Some(Landing::Half(self.side_at(x, y)));
        }
        let point = gtk::graphene::Point::new(x as f32, y as f32);
        self.tabs
            .borrow()
            .iter()
            .filter(|tab| tab.id != dragged && self.split_contains(tab.id))
            .find(|tab| {
                tab.content
                    .overlay
                    .compute_bounds(&self.stack)
                    .is_some_and(|area| area.contains_point(&point))
            })
            .map(|tab| Landing::Pane {
                id: tab.id,
                area: tab.content.overlay.clone(),
            })
    }

    fn side_at(&self, x: f64, y: f64) -> Side {
        Side::at(
            x,
            y,
            f64::from(self.stack.width()),
            f64::from(self.stack.height()),
        )
    }

    /// Lays the highlight over the area `landing` names.
    fn mark_snap(&self, zone: &gtk::Box, landing: Option<&Landing>) {
        let overlay = match landing {
            None => None,
            Some(Landing::Half(_)) => Some(self.active_tab().content.overlay.clone()),
            Some(Landing::Pane { area, .. }) => Some(area.clone()),
        };
        if zone.parent().as_ref() != overlay.as_ref().map(|overlay| overlay.upcast_ref()) {
            if let Some(parent) = zone.parent().and_downcast::<gtk::Overlay>() {
                parent.remove_overlay(zone);
            }
            if let Some(overlay) = &overlay {
                overlay.add_overlay(zone);
            }
        }
        let (Some(overlay), Some(landing)) = (overlay, landing) else {
            return;
        };
        let (halign, valign, size) = match landing {
            Landing::Half(side) => {
                let (halign, valign, across) = side.placement();
                let size = if across {
                    (overlay.width() / 2, -1)
                } else {
                    (-1, overlay.height() / 2)
                };
                (halign, valign, size)
            }
            Landing::Pane { .. } => (gtk::Align::Fill, gtk::Align::Fill, (-1, -1)),
        };
        zone.set_halign(halign);
        zone.set_valign(valign);
        zone.set_size_request(size.0, size.1);
    }

    /// Shows `dragged` in the pane that `target` has among four.
    pub(super) fn place_in_pane(self: &Rc<Self>, dragged: u64, target: u64) {
        let (panes, dividers) = {
            let split = self.split.borrow();
            let Some(split) = split.as_ref() else {
                return;
            };
            (
                panes::placed(&split.panes, dragged, target),
                split.dividers(),
            )
        };
        self.leave_split();
        if !panes.contains(&self.active.get()) {
            self.select_pane(dragged);
        }
        self.show_panes(PaneLayout::Four, &panes);
        self.place_dividers(dividers);
        self.persist_session();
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
        let tabs = if side.leads() {
            [dragged, active]
        } else {
            [active, dragged]
        };
        self.join_split(side.layout(), &tabs);
        self.persist_session();
    }
}

#[cfg(test)]
mod tests;
