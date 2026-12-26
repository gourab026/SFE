// SPDX-License-Identifier: MIT

//! The Icons view of a folder by month. Every month shows its entries in grids of a few
//! rows each, and only the grids near the viewport have their cards built, so a grid
//! elsewhere is empty space of the right height.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::{Rc, Weak},
    time::Duration,
};

use gtk::{gio, glib, prelude::*};

use super::{
    ICONS_CARD_SPACING, icons_card_extent,
    icons_pane::{IconsContext, icons_columns_for_width},
    icons_view::build_icons_view,
    pane::{PaneSection, pane_directory_name},
};
use crate::ui::marquee::{Marquee, MarqueeTarget, MarqueeTargets};

mod dates;
mod headings;
mod months;
mod place;
mod plan;
mod scroll;
#[cfg(test)]
mod tests;

use dates::Dates;
use headings::Heading;
use months::Months;
pub(super) use plan::Step;
use plan::{Dated, Group, GroupKey, Layout, Metrics, Spot};

/// New dates join the groups this often, and not while the user is in the middle of
/// something.
const REGROUP_EVERY: Duration = Duration::from_millis(250);
/// Before the first card is measured.
const COLUMNS_GUESS: usize = 6;
const HEADING_GUESS: i32 = 44;

/// One grid, showing the entries of its group from `number` times the grid's length on.
#[derive(Clone)]
struct Grid {
    key: GroupKey,
    number: usize,
    section: PaneSection,
    items: gio::ListStore,
    top: Rc<Cell<i32>>,
    height: Rc<Cell<i32>>,
}

/// What the grids show. `items` are the listing's own model items by group.
struct Plan {
    layout: Layout,
    keys: Vec<GroupKey>,
    items: Vec<Vec<glib::Object>>,
    spots: HashMap<glib::Object, Spot>,
    /// The place in `grids` of every group's first grid.
    first_grids: Vec<usize>,
}

/// Widgets around the scroller, made once it exists.
struct Frame {
    outer: gtk::Box,
    limit: gtk::Label,
    sticky: Heading,
    sticky_key: Rc<Cell<Option<GroupKey>>>,
    months: Months,
    targets: MarqueeTargets,
    band: gtk::Box,
}

pub(super) struct DateGroups {
    this: Weak<Self>,
    context: Rc<IconsContext>,
    source: gtk::StringList,
    listing: gtk::FilterListModel,
    content: gtk::Box,
    viewport: gtk::Viewport,
    scroll: gtk::ScrolledWindow,
    hover: gtk::DropControllerMotion,
    dates: Rc<Dates>,
    metrics: Cell<Metrics>,
    /// The largest cell measured at the present card size.
    cell: Cell<Option<(i32, i32)>>,
    grids: RefCell<Vec<Grid>>,
    headings: RefCell<HashMap<GroupKey, Heading>>,
    plan: RefCell<Plan>,
    frame: std::cell::OnceCell<Frame>,
    /// The item to bring into view once the pane has a size.
    pending_reveal: RefCell<Option<glib::Object>>,
    stale: Cell<bool>,
    settling: Cell<bool>,
    settle_queued: Cell<bool>,
    fit_queued: Cell<bool>,
    regroup_queued: Cell<bool>,
}

impl DateGroups {
    /// `first` is the pane's own section over an empty `ListStore`. It shows the folders.
    pub(super) fn new(
        context: &Rc<IconsContext>,
        first: &PaneSection,
        (source, listing): (&gtk::StringList, &gtk::FilterListModel),
    ) -> Rc<Self> {
        let content = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .accessible_role(gtk::AccessibleRole::Group)
            .valign(gtk::Align::Start)
            .build();
        crate::ui::accessibility::describe_entry_container(
            &content,
            &pane_directory_name(&context.browser, context.depth),
        );
        content.append(&first.view);
        let viewport = gtk::Viewport::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
        viewport.set_child(Some(&content));
        let scroll = gtk::ScrolledWindow::builder()
            .child(&viewport)
            .hscrollbar_policy(gtk::PolicyType::Automatic)
            .hexpand(true)
            .vexpand(true)
            .build();
        let hover = gtk::DropControllerMotion::new();
        scroll.add_controller(hover.clone());
        let metrics = Metrics {
            columns: COLUMNS_GUESS,
            row: icons_card_extent(context.thumbnail_size.get()).1 + 2,
            heading: HEADING_GUESS,
        };
        let groups = Rc::new_cyclic(|this| Self {
            this: this.clone(),
            context: context.clone(),
            source: source.clone(),
            listing: listing.clone(),
            content,
            viewport,
            scroll,
            hover,
            dates: Rc::default(),
            metrics: Cell::new(metrics),
            cell: Cell::new(None),
            grids: RefCell::new(vec![Grid::first(first)]),
            headings: RefCell::default(),
            plan: RefCell::new(Plan::empty(metrics)),
            frame: std::cell::OnceCell::new(),
            pending_reveal: RefCell::new(None),
            stale: Cell::new(true),
            settling: Cell::new(false),
            settle_queued: Cell::new(false),
            fit_queued: Cell::new(false),
            regroup_queued: Cell::new(false),
        });
        context.date_groups.replace(Rc::downgrade(&groups));
        groups.follow_changes();
        groups
    }

    pub(super) fn scroll(&self) -> &gtk::ScrolledWindow {
        &self.scroll
    }

    /// What holds every month, whichever of them has cards.
    pub(super) fn surface(&self) -> gtk::Widget {
        self.content.clone().upcast()
    }

    fn follow_changes(&self) {
        let weak = self.this.clone();
        self.listing.connect_items_changed(move |_, _, _, _| {
            if let Some(groups) = weak.upgrade() {
                groups.stale.set(true);
                groups.settle_soon();
            }
        });
        let weak = self.this.clone();
        self.scroll.vadjustment().connect_value_changed(move |_| {
            if let Some(groups) = weak.upgrade() {
                groups.follow_scroll();
            }
        });
        for adjustment in [self.scroll.vadjustment(), self.scroll.hadjustment()] {
            let weak = self.this.clone();
            adjustment.connect_page_size_notify(move |_| {
                if let Some(groups) = weak.upgrade() {
                    groups.fit_soon();
                }
            });
        }
    }

    /// Wraps the scroller's overlay with the current month, the list of months and the
    /// note about a cut listing.
    pub(super) fn frame(
        &self,
        overlay: &gtk::Overlay,
        targets: &MarqueeTargets,
        marquee: &Marquee,
    ) -> gtk::Box {
        let sticky_key = Rc::new(Cell::new(None));
        let (weak, shown) = (self.this.clone(), sticky_key.clone());
        let sticky = Heading::new(move || {
            if let (Some(groups), Some(key)) = (weak.upgrade(), shown.get()) {
                groups.select_group(key);
            }
        });
        sticky.row.add_css_class("sticky");
        sticky.row.set_valign(gtk::Align::Start);
        sticky.row.set_visible(false);
        overlay.add_overlay(&sticky.row);
        let weak = self.this.clone();
        let months = Months::new(move |key| {
            if let Some(groups) = weak.upgrade() {
                groups.jump_to(key);
            }
        });
        let limit = gtk::Label::new(None);
        limit.add_css_class("date-groups-limit");
        limit.set_xalign(0.0);
        limit.set_wrap(true);
        limit.set_visible(false);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        row.append(overlay);
        row.append(&months.scroll);
        let outer = gtk::Box::new(gtk::Orientation::Vertical, 0);
        outer.append(&limit);
        outer.append(&row);
        let frame = Frame {
            outer: outer.clone(),
            limit,
            sticky,
            sticky_key,
            months,
            targets: targets.clone(),
            band: marquee.band(),
        };
        let _ = self.frame.set(frame);
        outer
    }

    /// Says that the subfolders hold more photos than the listing took.
    pub(super) fn show_limit(&self, reached: bool) {
        let Some(frame) = self.frame.get() else {
            return;
        };
        if reached {
            frame.limit.set_label(&rust_i18n::t!(
                "Not every photo in the subfolders is shown. The list stops at %{limit}, or earlier when reading takes too long.",
                limit = crate::i18n::integer(crate::app::SUBFOLDER_PHOTOS_LIMIT as u64)
            ));
        }
        frame.limit.set_visible(reached);
    }

    /// Brings the grids up to date with the listing, when it changed.
    pub(super) fn settle(&self) {
        if !self.stale.get() || self.settling.replace(true) {
            return;
        }
        self.stale.set(false);
        let focused = self.focused_item();
        let anchor = self.anchor();
        let (keys, items) = self.group_listing();
        self.place(keys, items);
        self.refresh_targets();
        self.select(&self.context.browser.selected_positions(self.context.depth));
        self.settling.set(false);
        self.restore_anchor(anchor);
        self.refocus(focused);
        let weak = self.this.clone();
        self.dates.read_asked(move || {
            if let Some(groups) = weak.upgrade() {
                groups.regroup_later();
            }
        });
        self.fit_soon();
    }

    fn settle_soon(&self) {
        if self.settle_queued.replace(true) {
            return;
        }
        let weak = self.this.clone();
        // Ahead of the next layout, so no frame shows the old grids.
        glib::idle_add_local_full(glib::Priority::HIGH_IDLE, move || {
            if let Some(groups) = weak.upgrade() {
                groups.settle_queued.set(false);
                groups.settle();
            }
            glib::ControlFlow::Break
        });
    }

    fn regroup_later(&self) {
        if self.regroup_queued.replace(true) {
            return;
        }
        let weak = self.this.clone();
        glib::timeout_add_local(REGROUP_EVERY, move || {
            let Some(groups) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if groups.is_busy() {
                return glib::ControlFlow::Continue;
            }
            groups.regroup_queued.set(false);
            groups.stale.set(true);
            groups.settle();
            glib::ControlFlow::Break
        });
    }

    /// Moving entries now would pull them from under a drag, the selection band or an open editor.
    fn is_busy(&self) -> bool {
        let editing = || {
            self.grids.borrow().iter().any(|grid| {
                let bound = grid.section.bound_items.borrow();
                bound.iter().any(|bound| bound.edit.is_editing())
            })
        };
        self.context.scrolling.get()
            || self.hover.contains_pointer()
            || self
                .frame
                .get()
                .is_some_and(|frame| frame.band.is_visible())
            || editing()
    }

    fn group_listing(&self) -> (Vec<GroupKey>, Vec<Vec<glib::Object>>) {
        let shown: Vec<glib::Object> = (0..self.listing.n_items())
            .filter_map(|position| self.listing.item(position))
            .collect();
        if shown.is_empty() {
            self.dates.stop();
        }
        let sources: Vec<_> = shown
            .iter()
            .map(|item| self.context.source_index.of_item(item))
            .collect();
        let undated = Dated {
            folder: false,
            date: None,
        };
        let dated = self
            .context
            .browser
            .with_column_entries(self.context.depth, |entries| {
                sources
                    .iter()
                    .map(|source| {
                        source
                            .and_then(|source| entries.get(source))
                            .map_or(undated, |entry| self.dates.of(entry))
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_else(|| vec![undated; shown.len()]);
        plan::group(&dated)
            .into_iter()
            .map(|Group { key, items }| {
                let items = items
                    .into_iter()
                    .map(|position| shown[position as usize].clone())
                    .collect();
                (key, items)
            })
            .unzip()
    }

    fn refresh_targets(&self) {
        let Some(frame) = self.frame.get() else {
            return;
        };
        let targets = self
            .grids
            .borrow()
            .iter()
            .map(|grid| MarqueeTarget {
                selection: grid.section.selection.clone(),
                visit_items: grid.section.visit.clone(),
            })
            .collect();
        frame.targets.replace(targets);
    }

    /// Shows the browser's selection, given as positions in the source model.
    pub(super) fn select(&self, positions: &[usize]) {
        let grids = self.grids.borrow().clone();
        let mut picked: HashMap<usize, gtk::Bitset> = HashMap::new();
        {
            let plan = self.plan.borrow();
            for position in positions {
                let place = self
                    .source
                    .item(*position as u32)
                    .and_then(|item| plan.place_of(&item));
                if let Some((grid, position)) = place {
                    picked
                        .entry(grid)
                        .or_insert_with(gtk::Bitset::new_empty)
                        .add(position);
                }
            }
        }
        for (index, grid) in grids.iter().enumerate() {
            let selection = &grid.section.selection;
            let selected = picked.remove(&index).unwrap_or_else(gtk::Bitset::new_empty);
            let count = selection.n_items();
            if count > 0 && !selection.selection().equals(&selected) {
                let was_syncing = grid.section.syncing.replace(true);
                selection.set_selection(&selected, &gtk::Bitset::new_range(0, count));
                grid.section.syncing.set(was_syncing);
            }
        }
    }

    /// Adds a month's entries to the selection.
    fn select_group(&self, key: GroupKey) {
        self.settle();
        let (browser, depth) = (&self.context.browser, self.context.depth);
        let own: Vec<usize> = {
            let plan = self.plan.borrow();
            let Some(group) = plan.keys.iter().position(|candidate| *candidate == key) else {
                return;
            };
            plan.items[group]
                .iter()
                .filter_map(|item| self.context.source_index.of_item(item))
                .collect()
        };
        let focused = own.first().copied();
        let mut positions = if browser.take_load_cursor(depth) {
            Vec::new()
        } else {
            browser.selected_positions(depth)
        };
        positions.extend(own);
        positions.sort_unstable();
        positions.dedup();
        browser.set_selection(depth, &positions, focused);
        browser.commit_selection();
        self.select(&browser.selected_positions(depth));
    }
}

impl Plan {
    fn empty(metrics: Metrics) -> Self {
        Self {
            layout: Layout::new(std::iter::empty(), metrics),
            keys: Vec::new(),
            items: Vec::new(),
            spots: HashMap::new(),
            first_grids: Vec::new(),
        }
    }

    /// The grid that shows `item`, and the item's position in it.
    fn place_of(&self, item: &glib::Object) -> Option<(usize, u32)> {
        self.grid_of(*self.spots.get(item)?)
    }

    fn grid_of(&self, spot: Spot) -> Option<(usize, u32)> {
        let length = self.layout.grid_len();
        let grid = self.first_grids.get(spot.group)? + spot.index / length;
        Some((grid, (spot.index % length) as u32))
    }
}

/// A card with the space its cell keeps around it.
fn estimated_cell(context: &IconsContext) -> (i32, i32) {
    let (width, height) = icons_card_extent(context.thumbnail_size.get());
    (width + ICONS_CARD_SPACING, height + 2)
}
