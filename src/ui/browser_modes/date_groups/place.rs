// SPDX-License-Identifier: MIT

//! Building the grids a plan asks for, and measuring the cards they show.

use super::*;

impl Grid {
    pub(super) fn first(section: &PaneSection) -> Self {
        let items = section
            .view_model
            .clone()
            .downcast::<gio::ListStore>()
            .expect("the pane's own section shows a list store");
        Self {
            key: GroupKey::Folders,
            number: 0,
            section: section.clone(),
            items,
            top: Rc::default(),
            height: Rc::default(),
        }
    }

    fn new(context: &Rc<IconsContext>, key: GroupKey, number: usize) -> Self {
        let items = gio::ListStore::new::<gtk::StringObject>();
        let section = build_icons_view(context, &items);
        let grid = Self {
            key,
            number,
            section,
            items,
            top: Rc::default(),
            height: Rc::default(),
        };
        // Its cards come with the scroll position.
        grid.view().set_model(None::<&gtk::SelectionModel>);
        grid
    }

    pub(super) fn view(&self) -> gtk::GridView {
        self.section
            .view
            .clone()
            .downcast()
            .expect("Icons sections are grids")
    }

    pub(super) fn is_attached(&self) -> bool {
        self.view().model().is_some()
    }

    pub(super) fn attach(&self) {
        if !self.is_attached() {
            self.view().set_model(Some(&self.section.selection));
        }
    }

    pub(super) fn detach(&self) {
        self.view().set_model(None::<&gtk::SelectionModel>);
    }

    /// Shows `wanted`, touching only the part that differs.
    fn fill(&self, wanted: &[glib::Object]) {
        let shown: Vec<glib::Object> = (0..self.items.n_items())
            .filter_map(|position| self.items.item(position))
            .collect();
        let same = |(left, right): &(&glib::Object, &glib::Object)| left == right;
        let prefix = shown.iter().zip(wanted).take_while(same).count();
        if prefix == shown.len() && prefix == wanted.len() {
            return;
        }
        let suffix = shown[prefix..]
            .iter()
            .rev()
            .zip(wanted[prefix..].iter().rev())
            .take_while(same)
            .count();
        let was_syncing = self.section.syncing.replace(true);
        self.items.splice(
            prefix as u32,
            (shown.len() - prefix - suffix) as u32,
            &wanted[prefix..wanted.len() - suffix],
        );
        self.section.syncing.set(was_syncing);
    }

    fn set_place(&self, top: i32, height: i32, columns: u32) {
        self.top.set(top);
        self.height.set(height);
        let view = self.view();
        if view.height_request() != height {
            view.set_height_request(height);
        }
        if view.max_columns() != columns {
            view.set_max_columns(columns);
        }
        view.set_visible(height > 0);
    }
}

impl DateGroups {
    pub(super) fn place(&self, keys: Vec<GroupKey>, items: Vec<Vec<glib::Object>>) {
        let counts = keys.iter().copied().zip(items.iter().map(Vec::len));
        let layout = Layout::new(counts, self.metrics.get());
        let mut old: HashMap<(GroupKey, usize), Grid> = self
            .grids
            .take()
            .into_iter()
            .map(|grid| ((grid.key, grid.number), grid))
            .collect();
        let columns = layout.metrics().columns as u32;
        let mut grids = Vec::with_capacity(old.len());
        let mut above = None::<gtk::Widget>;
        if keys.first() != Some(&GroupKey::Folders)
            && let Some(first) = old.remove(&(GroupKey::Folders, 0))
        {
            first.fill(&[]);
            first.set_place(0, 0, columns);
            above = Some(first.section.view.clone());
            grids.push(first);
        }
        let mut first_grids = Vec::with_capacity(keys.len());
        for block in layout.blocks() {
            if block.number == 0 {
                let count = items[first_grids.len()].len();
                first_grids.push(grids.len());
                if let Some(heading) = self.heading(block.key, count) {
                    self.insert(&heading, &mut above);
                }
            }
            let group = first_grids.len() - 1;
            let grid = old
                .remove(&(block.key, block.number))
                .unwrap_or_else(|| Grid::new(&self.context, block.key, block.number));
            let range = layout.grid_range(items[group].len(), block.number);
            grid.fill(&items[group][range]);
            grid.set_place(block.top, block.height, columns);
            self.insert(&grid.section.view, &mut above);
            grids.push(grid);
        }
        self.show_sections(&grids);
        for grid in old.into_values() {
            grid.detach();
            self.content.remove(&grid.section.view);
        }
        self.drop_headings(&keys);
        self.grids.replace(grids);
        let spots = spots_of(&items);
        let shown_months: Vec<_> = keys
            .iter()
            .copied()
            .filter(|key| key.has_heading())
            .collect();
        self.plan.replace(Plan {
            layout,
            keys,
            items,
            spots,
            first_grids,
        });
        if let Some(frame) = self.frame.get() {
            frame.months.show(&shown_months);
        }
    }

    fn insert(&self, widget: &impl IsA<gtk::Widget>, above: &mut Option<gtk::Widget>) {
        let widget = widget.upcast_ref::<gtk::Widget>();
        // Groups never change places among themselves, so what is there stays.
        if widget.parent().is_none() {
            self.content.insert_child_after(widget, above.as_ref());
        }
        *above = Some(widget.clone());
    }

    fn show_sections(&self, grids: &[Grid]) {
        if let Some(sections) = self.context.sections.upgrade() {
            sections.replace(grids.iter().map(|grid| grid.section.clone()).collect());
        }
    }

    fn heading(&self, key: GroupKey, count: usize) -> Option<gtk::Box> {
        if !key.has_heading() {
            return None;
        }
        let heading = self
            .headings
            .borrow_mut()
            .entry(key)
            .or_insert_with(|| {
                let weak = self.this.clone();
                Heading::new(move || {
                    if let Some(groups) = weak.upgrade() {
                        groups.select_group(key);
                    }
                })
            })
            .clone();
        heading.show(key, count, self.context.click.multiple_selection.get());
        Some(heading.row)
    }

    fn drop_headings(&self, keys: &[GroupKey]) {
        let gone: Vec<_> = {
            let mut headings = self.headings.borrow_mut();
            let unused: Vec<_> = headings
                .keys()
                .copied()
                .filter(|key| !keys.contains(key))
                .collect();
            unused
                .into_iter()
                .filter_map(|key| headings.remove(&key))
                .collect()
        };
        for heading in gone {
            self.content.remove(&heading.row);
        }
    }

    pub(super) fn fit_soon(&self) {
        if self.fit_queued.replace(true) {
            return;
        }
        let weak = self.this.clone();
        glib::idle_add_local_full(glib::Priority::HIGH_IDLE, move || {
            if let Some(groups) = weak.upgrade() {
                groups.fit_queued.set(false);
                groups.fit();
            }
            glib::ControlFlow::Break
        });
    }

    /// The cards got another size.
    pub(in crate::ui::browser_modes) fn resized(&self) {
        self.cell.set(None);
        self.fit();
    }

    /// Follows the width of the pane and the size of its cards.
    fn fit(&self) {
        self.settle();
        if let Some(frame) = self.frame.get() {
            frame.months.fit(frame.outer.width());
        }
        // Another number of columns can bring other cards, which measure differently.
        for _ in 0..3 {
            self.settle();
            self.follow_scroll();
            let metrics = self.measure();
            if self.metrics.replace(metrics) == metrics {
                break;
            }
            self.stale.set(true);
        }
        self.settle();
        self.reveal_pending();
        self.follow_scroll();
    }

    fn measure(&self) -> Metrics {
        let old = self.metrics.get();
        // A taller card scrolled in must not make the rows shrink again when it leaves.
        let cell = match (self.largest_cell(), self.cell.get()) {
            (Some(found), Some(known)) => Some((found.0.max(known.0), found.1.max(known.1))),
            (found, known) => found.or(known),
        };
        self.cell.set(cell);
        let (width, row) = cell.unwrap_or_else(|| estimated_cell(&self.context));
        let page = self.scroll.hadjustment().page_size() as i32;
        let columns = if page > 0 {
            icons_columns_for_width(page, width, self.context.density.get()) as usize
        } else {
            old.columns
        };
        let heading = self
            .headings
            .borrow()
            .values()
            .next()
            .map(|heading| heading.row.measure(gtk::Orientation::Vertical, -1).1)
            .filter(|height| *height > 0)
            .unwrap_or(old.heading);
        Metrics {
            columns,
            row,
            heading,
        }
    }

    fn largest_cell(&self) -> Option<(i32, i32)> {
        let grids = self.grids.borrow();
        let mut largest = None::<(i32, i32)>;
        for grid in grids.iter().filter(|grid| grid.is_attached()) {
            for bound in grid.section.bound_items.borrow().iter() {
                let Some(cell) = bound.widget.upgrade().and_then(|card| card.parent()) else {
                    continue;
                };
                let width = cell.measure(gtk::Orientation::Horizontal, -1).0;
                let height = cell.measure(gtk::Orientation::Vertical, -1).0;
                if width > 0 && height > 0 {
                    let (wide, high) = largest.unwrap_or_default();
                    largest = Some((wide.max(width), high.max(height)));
                }
            }
        }
        largest
    }
}

fn spots_of(items: &[Vec<glib::Object>]) -> HashMap<glib::Object, Spot> {
    items
        .iter()
        .enumerate()
        .flat_map(|(group, items)| {
            items
                .iter()
                .enumerate()
                .map(move |(index, item)| (item.clone(), Spot { group, index }))
        })
        .collect()
}
