// SPDX-License-Identifier: MIT

//! Scrolling, the keyboard cursor, and which grids have cards.

use super::*;

/// The page assumed before the pane has a size.
const PAGE_GUESS: f64 = 900.0;

/// An item and how far the viewport's top is below that item's row.
pub(super) struct Anchor {
    item: glib::Object,
    offset: i32,
}

impl DateGroups {
    fn page(&self) -> f64 {
        let page = self.scroll.vadjustment().page_size();
        if page > 0.0 { page } else { PAGE_GUESS }
    }

    pub(super) fn follow_scroll(&self) {
        if self.settling.get() {
            return;
        }
        self.attach_around_view();
        self.show_current_month();
    }

    fn attach_around_view(&self) {
        let (value, page) = (self.scroll.vadjustment().value(), self.page());
        let (from, to) = ((value - page) as i32, (value + 2.0 * page) as i32);
        let grids = self.grids.borrow().clone();
        let mut attached = false;
        for grid in &grids {
            let (top, bottom) = (grid.top.get(), grid.top.get() + grid.height.get());
            let near = top < to && bottom > from && grid.height.get() > 0;
            if near && !grid.is_attached() {
                grid.attach();
                attached = true;
            } else if !near && grid.is_attached() && !self.must_stay(grid) {
                grid.detach();
            }
        }
        if attached {
            self.fit_soon();
        }
    }

    /// Focus, an open editor or a drag would be lost with the cards.
    fn must_stay(&self, grid: &Grid) -> bool {
        let focused = self.scroll.root().and_then(|root| root.focus());
        self.hover.contains_pointer()
            || super::super::focus::widget_has_focus(&grid.section.view, focused.as_ref())
            || grid
                .section
                .bound_items
                .borrow()
                .iter()
                .any(|bound| bound.edit.is_editing())
    }

    fn show_current_month(&self) {
        let Some(frame) = self.frame.get() else {
            return;
        };
        let top = self.scroll.vadjustment().value() as i32;
        let (current, count) = {
            let plan = self.plan.borrow();
            let current = plan.layout.group_at(top);
            let count = current
                .and_then(|(key, _)| plan.keys.iter().position(|shown| *shown == key))
                .map_or(0, |group| plan.items[group].len());
            (current, count)
        };
        let sticky = current
            .filter(|(_, scrolled)| *scrolled)
            .map(|(key, _)| key);
        if let Some(key) = sticky {
            let selects = self.context.click.multiple_selection.get();
            frame.sticky.show(key, count, selects);
        }
        frame.sticky_key.set(sticky);
        frame.sticky.row.set_visible(sticky.is_some());
        let key = current.map(|(key, _)| key).filter(|key| key.has_heading());
        frame.months.mark(key);
    }

    pub(super) fn jump_to(&self, key: GroupKey) {
        self.settle();
        let top = self.plan.borrow().layout.group_top(key);
        if let Some(top) = top {
            self.scroll_to(top);
        }
    }

    /// Layout tells the scroller about a new height only later, so it is set here.
    fn scroll_to(&self, top: i32) {
        let adjustment = self.scroll.vadjustment();
        let page = adjustment.page_size();
        let upper = f64::from(self.plan.borrow().layout.height()).max(page);
        adjustment.configure(
            f64::from(top).clamp(0.0, upper - page),
            0.0,
            upper,
            adjustment.step_increment(),
            adjustment.page_increment(),
            page,
        );
        self.follow_scroll();
    }

    pub(super) fn anchor(&self) -> Option<Anchor> {
        let value = self.scroll.vadjustment().value() as i32;
        if value <= 0 {
            return None;
        }
        let plan = self.plan.borrow();
        let spot = plan.layout.spot_at(value)?;
        let item = plan.items.get(spot.group)?.get(spot.index)?.clone();
        let offset = value - plan.layout.row_top(spot)?;
        Some(Anchor { item, offset })
    }

    pub(super) fn restore_anchor(&self, anchor: Option<Anchor>) {
        let top = anchor.and_then(|anchor| {
            let plan = self.plan.borrow();
            let spot = *plan.spots.get(&anchor.item)?;
            Some(plan.layout.row_top(spot)? + anchor.offset)
        });
        match top {
            Some(top) => self.scroll_to(top),
            None => self.follow_scroll(),
        }
    }

    /// The section and view position of an entry, given by its source position.
    pub(in crate::ui::browser_modes) fn view_position_of(
        &self,
        source: usize,
    ) -> Option<(PaneSection, u32)> {
        self.settle();
        let item = self.source.item(source as u32)?;
        let (grid, position) = self.plan.borrow().place_of(&item)?;
        let section = self.grids.borrow().get(grid)?.section.clone();
        Some((section, position))
    }

    fn grid_showing(&self, view: &gtk::Widget) -> Option<Grid> {
        self.grids
            .borrow()
            .iter()
            .find(|grid| grid.section.view == *view)
            .cloned()
    }

    /// Scrolls the entry at `position` of `view` into sight and gives it a card.
    pub(in crate::ui::browser_modes) fn reveal(&self, view: &gtk::Widget, position: u32) {
        let Some(grid) = self.grid_showing(view) else {
            return;
        };
        grid.attach();
        if self.scroll.vadjustment().page_size() <= 0.0 {
            self.pending_reveal.replace(grid.items.item(position));
            return;
        }
        let metrics = self.plan.borrow().layout.metrics();
        let row = grid.top.get() + (position as usize / metrics.columns) as i32 * metrics.row;
        let value = self.scroll.vadjustment().value() as i32;
        let page = self.scroll.vadjustment().page_size() as i32;
        // The current month covers the first line of the viewport.
        let covered = if grid.key.has_heading() {
            metrics.heading
        } else {
            0
        };
        if row - covered < value {
            self.scroll_to(row - covered);
        } else if row + metrics.row > value + page {
            self.scroll_to((row + metrics.row - page).min(row - covered));
        }
    }

    pub(super) fn reveal_pending(&self) {
        if self.scroll.vadjustment().page_size() <= 0.0 {
            return;
        }
        let Some(item) = self.pending_reveal.take() else {
            return;
        };
        let place = self.plan.borrow().place_of(&item);
        let shown = place.and_then(|(grid, position)| {
            let view = self.grids.borrow().get(grid)?.section.view.clone();
            Some((view, position))
        });
        if let Some((view, position)) = shown {
            self.reveal(&view, position);
        }
    }

    /// Focuses the entry at `position` of `view` without the scrolling GTK would add.
    pub(in crate::ui::browser_modes) fn focus(&self, view: &gtk::Widget, position: u32) {
        let Some(grid) = self.grid_showing(view) else {
            return;
        };
        grid.attach();
        if position >= grid.items.n_items() {
            return;
        }
        self.viewport.set_scroll_to_focus(false);
        grid.view()
            .scroll_to(position, gtk::ListScrollFlags::FOCUS, None);
        self.viewport.set_scroll_to_focus(true);
    }

    fn focused_place(&self) -> Option<(Grid, u32)> {
        let focused = self.scroll.root()?.focus()?;
        self.grids.borrow().iter().find_map(|grid| {
            if !focused.is_ancestor(&grid.section.view) {
                return None;
            }
            let (position, _) = super::super::focus::focused_section_item(&grid.section, &focused)?;
            Some((grid.clone(), position))
        })
    }

    pub(super) fn focused_item(&self) -> Option<glib::Object> {
        let (grid, position) = self.focused_place()?;
        grid.items.item(position)
    }

    /// Focus follows an entry that moved to another grid.
    pub(super) fn refocus(&self, item: Option<glib::Object>) {
        let Some(item) = item.filter(|item| self.focused_item().as_ref() != Some(item)) else {
            return;
        };
        let place = self.plan.borrow().place_of(&item);
        let shown = place.and_then(|(grid, position)| {
            let view = self.grids.borrow().get(grid)?.section.view.clone();
            Some((view, position))
        });
        if let Some((view, position)) = shown {
            self.focus(&view, position);
        }
    }

    /// The source position an arrow key moves to from the focused entry. The outer
    /// `None` says that no entry has focus, the inner one that the edge is reached.
    pub(in crate::ui::browser_modes) fn step(&self, step: Step) -> Option<Option<usize>> {
        self.settle();
        let item = self.focused_item()?;
        let plan = self.plan.borrow();
        let from = *plan.spots.get(&item)?;
        let target = plan
            .layout
            .step(from, step)
            .and_then(|spot| plan.items.get(spot.group)?.get(spot.index));
        Some(target.and_then(|item| self.context.source_index.of_item(item)))
    }
}
