// SPDX-License-Identifier: MIT

//! Drag a tab, or a folder of the sidebar, onto the files to show it beside the
//! current tab: the half of the window under the pointer lights up, and dropping
//! there splits the view. With four panes the one under the pointer lights up and
//! takes it.

use std::rc::Rc;

use gtk::{gdk, glib, prelude::*};

use super::{
    Tab, TabWindow,
    panes::{self, PaneLayout},
};
use crate::{model::Location, ui::window::pinned_drop};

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
    pub(super) fn leads(self) -> bool {
        matches!(self, Self::Left | Self::Top)
    }
}

enum Dragged {
    Tab(u64),
    Folder(Location),
}

/// Where a dragged tab or folder would land.
pub(super) struct Landing {
    id: u64,
    area: gtk::Overlay,
    /// `None` takes the whole pane.
    side: Option<Side>,
}

impl Landing {
    pub(super) fn on(tab: &Tab, side: Option<Side>) -> Self {
        Self {
            id: tab.id,
            area: tab.content.overlay.clone(),
            side,
        }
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
            let landing = state
                .dragged(target, target.value().as_ref())
                .and_then(|dragged| state.landing(&dragged, x, y));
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
        target.connect_drop(move |target, value, x, y| {
            let Some(state) = weak.upgrade() else {
                return false;
            };
            state.mark_snap(&zone, None);
            let Some(dragged) = state.dragged(target, Some(value)) else {
                return false;
            };
            let Some(landing) = state.landing(&dragged, x, y) else {
                return false;
            };
            let Landing { id, side, .. } = landing;
            match (dragged, side) {
                (Dragged::Tab(tab), Some(side)) => state.snap(tab, side),
                (Dragged::Tab(tab), None) => state.place_in_pane(tab, id),
                (Dragged::Folder(folder), side) => {
                    return target.current_drop().is_some_and(|drop| {
                        state.once_dropped(&drop, move |state| match side {
                            Some(side) => state.open_beside(&folder, side, id),
                            None => state.open_in_pane(&folder, id),
                        })
                    });
                }
            }
            true
        });
        self.stack.add_controller(target);
    }

    fn dragged(&self, target: &gtk::DropTarget, value: Option<&glib::Value>) -> Option<Dragged> {
        let folder = target
            .current_drop()
            .as_ref()
            .and_then(pinned_drop::dragged_location);
        match folder {
            Some(folder) => (!self.blocked()).then_some(Dragged::Folder(folder)),
            None => self.snappable(value).map(Dragged::Tab),
        }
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

    fn landing(&self, dragged: &Dragged, x: f64, y: f64) -> Option<Landing> {
        let point = gtk::graphene::Point::new(x as f32, y as f32);
        let tab = match dragged {
            Dragged::Tab(tab) => Some(*tab),
            // Over the sidebar a place is sorted or pinned.
            Dragged::Folder(_) if !self.files_area()?.contains_point(&point) => return None,
            Dragged::Folder(_) => None,
        };
        if self.layout() == PaneLayout::Four {
            let pane = self.pane_at(&point, tab)?;
            return Some(Landing::on(&pane, None));
        }
        // Pressing on the sidebar made its own pane the active one.
        let beside = match dragged {
            Dragged::Tab(_) => None,
            Dragged::Folder(_) => self.pane_at(&point, None),
        };
        let beside = beside.unwrap_or_else(|| self.active_tab());
        Some(Landing::on(&beside, Some(self.side_at(x, y))))
    }

    fn pane_at(&self, point: &gtk::graphene::Point, except: Option<u64>) -> Option<Rc<Tab>> {
        self.tabs
            .borrow()
            .iter()
            .filter(|pane| Some(pane.id) != except && self.split_contains(pane.id))
            .find(|pane| {
                pane.content
                    .overlay
                    .compute_bounds(&self.stack)
                    .is_some_and(|area| area.contains_point(point))
            })
            .cloned()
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
    pub(super) fn mark_snap(&self, zone: &gtk::Box, landing: Option<&Landing>) {
        let overlay = landing.map(|landing| landing.area.clone());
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
        let (halign, valign, size) = match landing.side {
            Some(side) => {
                let (halign, valign, across) = side.placement();
                let size = if across {
                    (overlay.width() / 2, -1)
                } else {
                    (-1, overlay.height() / 2)
                };
                (halign, valign, size)
            }
            None => (gtk::Align::Fill, gtk::Align::Fill, (-1, -1)),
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
        self.join_beside(dragged, active, side);
    }

    fn join_beside(self: &Rc<Self>, dragged: Rc<Tab>, current: Rc<Tab>, side: Side) {
        let tabs = if side.leads() {
            [dragged, current]
        } else {
            [current, dragged]
        };
        self.join_split(side.layout(), &tabs);
        self.persist_session();
    }

    /// Opens `folder` in a new tab on `side` of the tab `beside`, replacing any split.
    pub(super) fn open_beside(self: &Rc<Self>, folder: &Location, side: Side, beside: u64) {
        let active = self.active_tab();
        let beside = self
            .tabs
            .borrow()
            .iter()
            .find(|tab| tab.id == beside)
            .cloned()
            .unwrap_or_else(|| active.clone());
        self.open_in_new_tab(folder.clone());
        let opened = self.active_tab();
        if opened.id != active.id {
            self.join_beside(opened, beside, side);
        }
    }

    /// Opens `folder` in a new tab that takes the place of `target` among four panes.
    pub(super) fn open_in_pane(self: &Rc<Self>, folder: &Location, target: u64) {
        let (shown, dividers) = {
            let split = self.split.borrow();
            let Some(split) = split.as_ref() else {
                return;
            };
            (split.panes.clone(), split.dividers())
        };
        self.open_in_new_tab(folder.clone());
        let opened = self.active.get();
        if shown.contains(&opened) {
            return;
        }
        self.show_panes(PaneLayout::Four, &panes::placed(&shown, opened, target));
        self.place_dividers(dividers);
        self.persist_session();
    }

    /// Runs `open` after the drag has ended: a split moves the dragged row to
    /// another place in the window.
    pub(super) fn once_dropped(
        self: &Rc<Self>,
        drop: &gdk::Drop,
        open: impl Fn(&Rc<Self>) + 'static,
    ) -> bool {
        let Some(drag) = drop.drag() else {
            return false;
        };
        let weak = Rc::downgrade(self);
        let open = Rc::new(open);
        drag.connect_dnd_finished(move |_| {
            let (weak, open) = (weak.clone(), open.clone());
            glib::idle_add_local_once(move || {
                if let Some(state) = weak.upgrade() {
                    open(&state);
                }
            });
        });
        true
    }
}

#[cfg(test)]
mod tests;
