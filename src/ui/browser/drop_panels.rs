// SPDX-License-Identifier: MIT

//! Panels that open beside a folder while files are held over it and list its subfolders,
//! to drop on or to hold over in turn.

use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    time::Duration,
};

use gtk::{glib, prelude::*};

use crate::{
    model::{FileEntry, Location},
    services::LoadHandle,
    ui::browser::{
        ViewState,
        clipboard::{
            FileDropState, PreparedFileDrop, file_drag_hover_target, file_drop_action,
            prepare_file_drop_target,
        },
        collection::cancel_source,
        content_drop::{DropHandler, attach_drop_target, commit_dropped_value},
        drag_card,
        entry::entry_icon,
        paths::is_trash_location,
    },
};

/// Sooner than a held folder opens, so the panel is there to move into first.
const OPEN_DELAY: Duration = Duration::from_millis(400);
/// Long enough to cross from a folder to its panel.
const CLOSE_DELAY: Duration = Duration::from_millis(250);
/// Extra hold before a folder opens in place while its panel shows.
const LONGER_HOLD: Duration = Duration::from_millis(900);

const WIDTH: i32 = 224;
const MAX_LIST_HEIGHT: i32 = 280;
/// From the pointer to the panel's edge.
const POINTER_GAP: f32 = 24.0;
const PANEL_GAP: f32 = 4.0;

/// Open panels, outermost first; each lists a folder of the one before it.
#[derive(Default)]
pub(super) struct DropPanels {
    open: RefCell<Vec<Panel>>,
    held: RefCell<Option<Held>>,
    closing: RefCell<Option<glib::SourceId>>,
}

struct Panel {
    folder: Location,
    widget: gtk::Box,
}

/// The folder the pointer rests on, at `level` panels deep, and what waits for it.
struct Held {
    folder: Location,
    level: usize,
    timer: RefCell<Option<glib::SourceId>>,
    longer_hold: RefCell<Option<glib::SourceId>>,
    _load: Rc<RefCell<Option<LoadHandle>>>,
}

impl Drop for Held {
    fn drop(&mut self) {
        cancel_source(&self.timer);
        cancel_source(&self.longer_hold);
    }
}

/// Where a panel opens: `row` is the folder's row and `x` the pointer inside it.
#[derive(Clone)]
pub(in crate::ui) struct HeldRow {
    pub(in crate::ui) row: glib::WeakRef<gtk::Widget>,
    pub(in crate::ui) x: f64,
}

impl DropPanels {
    fn holds(&self, folder: &Location, level: usize) -> bool {
        self.held
            .borrow()
            .as_ref()
            .is_some_and(|held| held.level == level && held.folder == *folder)
    }

    fn shows(&self, folder: &Location, level: usize) -> bool {
        self.open
            .borrow()
            .get(level)
            .is_some_and(|panel| panel.folder == *folder)
    }

    fn close_from(&self, level: usize, overlay: &gtk::Overlay) {
        let closed = {
            let mut open = self.open.borrow_mut();
            let level = level.min(open.len());
            open.split_off(level)
        };
        for panel in closed {
            overlay.remove_overlay(&panel.widget);
        }
    }
}

impl ViewState {
    /// Files are held over `folder`. Repeated calls for the same folder change nothing.
    pub(in crate::ui) fn hold_drop_over(self: &Rc<Self>, folder: &Location, row: HeldRow) {
        self.hold_at(0, folder, row);
    }

    fn hold_at(self: &Rc<Self>, level: usize, folder: &Location, row: HeldRow) {
        let panels = &self.drop_panels;
        cancel_source(&panels.closing);
        if panels.holds(folder, level) {
            return;
        }
        panels.held.take();
        let load = Rc::new(RefCell::new(None));
        let timer = RefCell::new(None);
        if panels.shows(folder, level) {
            panels.close_from(level + 1, &self.overlay);
        } else if !is_trash_location(folder) && !folder.is_collection() {
            timer.replace(Some(self.open_drop_panel_later(level, folder, row, &load)));
        }
        panels.held.replace(Some(Held {
            folder: folder.clone(),
            level,
            timer,
            longer_hold: RefCell::new(None),
            _load: load,
        }));
    }

    fn open_drop_panel_later(
        self: &Rc<Self>,
        level: usize,
        folder: &Location,
        row: HeldRow,
        load: &Rc<RefCell<Option<LoadHandle>>>,
    ) -> glib::SourceId {
        let state = Rc::downgrade(self);
        let folder = folder.clone();
        let load = load.clone();
        glib::timeout_add_local_once(OPEN_DELAY, move || {
            let Some(state) = state.upgrade() else {
                return;
            };
            if let Some(held) = state.drop_panels.held.borrow().as_ref() {
                held.timer.borrow_mut().take();
            }
            load.replace(Some(state.load_drop_panel(level, folder, row)));
        })
    }

    fn load_drop_panel(
        self: &Rc<Self>,
        level: usize,
        folder: Location,
        row: HeldRow,
    ) -> LoadHandle {
        let state = Rc::downgrade(self);
        self.browser
            .list_subfolders(folder.clone(), move |folders| {
                let Some(state) = state.upgrade() else {
                    return;
                };
                if !state.drop_panels.holds(&folder, level) {
                    return;
                }
                state.drop_panels.close_from(level, &state.overlay);
                if !folders.is_empty() {
                    state.show_drop_panel(level, folder, folders, &row);
                }
            })
    }

    fn show_drop_panel(
        self: &Rc<Self>,
        level: usize,
        folder: Location,
        folders: Vec<FileEntry>,
        held: &HeldRow,
    ) {
        let Some(row) = held.row.upgrade() else {
            return;
        };
        let Some(bounds) = row.compute_bounds(&self.overlay) else {
            return;
        };
        let widget = self.build_drop_panel(level, &folder, folders);
        let (_, height, _, _) = widget.measure(gtk::Orientation::Vertical, WIDTH);
        let pointer = bounds.x() + held.x as f32;
        // A listing row can span the window, so its panel opens by the pointer. Deeper ones
        // open beside the panel they come from, which keeps its other folders in reach.
        let sides = if level == 0 {
            (pointer - POINTER_GAP, pointer + POINTER_GAP)
        } else {
            (
                bounds.x() - PANEL_GAP,
                bounds.x() + bounds.width() + PANEL_GAP,
            )
        };
        let (x, y) = panel_position(PanelSpace {
            sides,
            top: bounds.y(),
            height: height as f32,
            area: (self.overlay.width() as f32, self.overlay.height() as f32),
        });
        widget.set_margin_start(x);
        widget.set_margin_top(y);
        self.overlay.add_overlay(&widget);
        self.drop_panels
            .open
            .borrow_mut()
            .push(Panel { folder, widget });
    }

    fn build_drop_panel(
        self: &Rc<Self>,
        level: usize,
        folder: &Location,
        folders: Vec<FileEntry>,
    ) -> gtk::Box {
        let panel = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .accessible_role(gtk::AccessibleRole::Group)
            .halign(gtk::Align::Start)
            .valign(gtk::Align::Start)
            .overflow(gtk::Overflow::Hidden)
            .can_focus(false)
            .width_request(WIDTH)
            .build();
        panel.add_css_class("peek-popover");
        crate::ui::accessibility::set_label(
            &panel,
            &rust_i18n::t!("Folders in %{folder}", folder = folder.display_name()),
        );
        let heading = gtk::Label::builder()
            .label(folder.display_name())
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::Middle)
            .build();
        let header = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        header.add_css_class("column-header");
        header.append(&heading);
        panel.append(&header);
        panel.append(&self.drop_panel_list(level + 1, folders));

        let motion = gtk::DropControllerMotion::new();
        let state = Rc::downgrade(self);
        motion.connect_enter(move |_, _, _| {
            if let Some(state) = state.upgrade() {
                cancel_source(&state.drop_panels.closing);
            }
        });
        let state = Rc::downgrade(self);
        motion.connect_leave(move |_| {
            if let Some(state) = state.upgrade() {
                state.leave_drop_panels();
            }
        });
        panel.add_controller(motion);
        panel
    }

    /// `level` is the one a panel opened from this list gets.
    fn drop_panel_list(
        self: &Rc<Self>,
        level: usize,
        folders: Vec<FileEntry>,
    ) -> gtk::ScrolledWindow {
        let names: Vec<_> = folders
            .iter()
            .map(|folder| folder.display_name.as_str())
            .collect();
        let model = gtk::StringList::new(&names);
        let rows = PanelRows {
            state: Rc::downgrade(self),
            folders: folders.into(),
            level,
        };
        let list = gtk::ListView::new(
            Some(gtk::NoSelection::new(Some(model))),
            Some(rows.factory()),
        );
        list.set_focusable(false);
        list.add_css_class("file-list");
        gtk::ScrolledWindow::builder()
            .child(&list)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .max_content_height(MAX_LIST_HEIGHT)
            .propagate_natural_height(true)
            .build()
    }

    /// The pointer left a held folder or a panel; the panels close unless it enters another.
    pub(in crate::ui) fn leave_drop_panels(self: &Rc<Self>) {
        let panels = &self.drop_panels;
        panels.held.take();
        cancel_source(&panels.closing);
        if panels.open.borrow().is_empty() {
            return;
        }
        let state = Rc::downgrade(self);
        let source = glib::timeout_add_local_once(CLOSE_DELAY, move || {
            if let Some(state) = state.upgrade() {
                state.drop_panels.closing.take();
                state.close_drop_panels();
            }
        });
        panels.closing.replace(Some(source));
    }

    /// GTK still finishes the drop on the panel's own row when its handler returns.
    pub(super) fn close_drop_panels_after_drop(self: &Rc<Self>) {
        self.drop_panels.held.take();
        let state = Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            if let Some(state) = state.upgrade() {
                state.close_drop_panels();
            }
        });
    }

    pub(in crate::ui) fn close_drop_panels(&self) {
        self.drop_panels.held.take();
        cancel_source(&self.drop_panels.closing);
        self.drop_panels.close_from(0, &self.overlay);
    }

    /// A folder held long enough to open in place. While its panel shows, it needs a longer
    /// hold, so that there is time to choose a subfolder instead.
    pub(in crate::ui) fn open_held_folder(self: &Rc<Self>, folder: Location) {
        if !self.drop_panels.shows(&folder, 0) {
            self.close_drop_panels();
            self.browser.navigate_location(folder, false);
            return;
        }
        let held = self.drop_panels.held.borrow();
        let Some(held) = held.as_ref().filter(|held| held.folder == folder) else {
            return;
        };
        if held.longer_hold.borrow().is_some() {
            return;
        }
        let state = Rc::downgrade(self);
        let source = glib::timeout_add_local_once(LONGER_HOLD, move || {
            let Some(state) = state.upgrade() else {
                return;
            };
            if let Some(held) = state.drop_panels.held.borrow().as_ref() {
                held.longer_hold.borrow_mut().take();
            }
            state.close_drop_panels();
            state.browser.navigate_location(folder, false);
        });
        held.longer_hold.replace(Some(source));
    }
}

struct PanelSpace {
    /// Where a panel on the left ends and one on the right starts.
    sides: (f32, f32),
    top: f32,
    height: f32,
    area: (f32, f32),
}

/// On the right where it fits, otherwise on the left, and never past the bottom.
fn panel_position(space: PanelSpace) -> (i32, i32) {
    let (width, height) = space.area;
    let right = space.sides.1;
    let left = space.sides.0 - WIDTH as f32;
    let x = if right + WIDTH as f32 <= width || left < 0.0 {
        right.min(width - WIDTH as f32)
    } else {
        left
    };
    let y = space.top.min(height - space.height);
    (x.max(0.0) as i32, y.max(0.0) as i32)
}

struct PanelRows {
    state: Weak<ViewState>,
    folders: Rc<[FileEntry]>,
    level: usize,
}

impl PanelRows {
    fn factory(self) -> gtk::SignalListItemFactory {
        let factory = gtk::SignalListItemFactory::new();
        let rows = Rc::new(self);
        let bound = rows.clone();
        factory.connect_setup(move |_, item| {
            if let Some(item) = item.downcast_ref::<gtk::ListItem>() {
                rows.set_up(item);
            }
        });
        factory.connect_bind(move |_, item| {
            if let Some(item) = item.downcast_ref::<gtk::ListItem>() {
                bound.bind(item);
            }
        });
        factory.connect_unbind(|_, item| crate::ui::thumbnail::cancel_list_item_thumbnails(item));
        factory
    }

    fn set_up(&self, item: &gtk::ListItem) {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        row.add_css_class("file-row");
        let icon = crate::ui::thumbnail::ThumbnailSlot::new(17);
        icon.add_css_class("file-icon");
        let label = gtk::Label::builder()
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::Middle)
            .build();
        row.append(&icon);
        row.append(&label);
        item.set_activatable(false);
        item.set_child(Some(&row));
        self.install_drop_target(&row, item);
    }

    fn bind(&self, item: &gtk::ListItem) {
        let Some(folder) = self.folders.get(item.position() as usize) else {
            return;
        };
        let Some(icon) = item
            .child()
            .and_then(|row| row.first_child())
            .and_downcast::<crate::ui::thumbnail::ThumbnailSlot>()
        else {
            return;
        };
        if let Some(label) = icon.next_sibling().and_downcast::<gtk::Label>() {
            label.set_label(&folder.display_name);
        }
        crate::ui::thumbnail::set_thumbnail_or_icon(&icon, folder, entry_icon(folder), 17, 24);
    }

    fn install_drop_target(&self, row: &gtk::Box, item: &gtk::ListItem) {
        let folders = self.folders.clone();
        let shown = item.downgrade();
        let PreparedFileDrop {
            target: drop,
            state: drop_state,
        } = prepare_file_drop_target(move || {
            let position = shown.upgrade()?.position();
            Some(folders.get(position as usize)?.location.clone())
        });
        let hover = Rc::new(PanelRowHover {
            state: self.state.clone(),
            drop_state: drop_state.clone(),
            row: row.downgrade(),
            level: self.level,
            x: Cell::new(0.0),
        });
        let entered = hover.clone();
        drop.connect_enter(move |target, x, _| entered.track(target, x));
        let moved = hover.clone();
        drop.connect_motion(move |target, x, _| moved.track(target, x));
        let offered = hover.clone();
        drop.connect_value_notify(move |target| {
            if target.current_drop().is_some() {
                offered.track(target, offered.x.get());
            }
        });
        let left = hover.clone();
        drop.connect_leave(move |_| left.mark(false));
        let handler: DropHandler = {
            let state = self.state.clone();
            Rc::new(move |destination, request| {
                if let Some(state) = state.upgrade() {
                    state.commit_drop(destination, request);
                }
            })
        };
        let dropped = handler.clone();
        let state_for_drop = drop_state.clone();
        drop.connect_drop(move |target, value, _, _| {
            hover.mark(false);
            let Some(destination) = state_for_drop.destination() else {
                return false;
            };
            let dropped = dropped.clone();
            commit_dropped_value(
                target,
                value,
                destination,
                &state_for_drop,
                move |destination, request| dropped(destination, request),
            )
        });
        attach_drop_target(row, &drop, &drop_state, handler);
    }
}

struct PanelRowHover {
    state: Weak<ViewState>,
    drop_state: Rc<FileDropState>,
    row: glib::WeakRef<gtk::Box>,
    level: usize,
    x: Cell<f64>,
}

impl PanelRowHover {
    fn track(&self, target: &gtk::DropTarget, x: f64) -> gtk::gdk::DragAction {
        self.x.set(x);
        let action = file_drop_action(target, &self.drop_state);
        let folder = file_drag_hover_target(&self.drop_state, target);
        self.mark(folder.is_some());
        if let (Some(state), Some(folder), Some(row)) =
            (self.state.upgrade(), folder, self.row.upgrade())
        {
            let row = row.upcast::<gtk::Widget>().downgrade();
            state.hold_at(self.level, &folder, HeldRow { row, x });
        }
        action
    }

    fn mark(&self, hovered: bool) {
        let Some(row) = self.row.upgrade() else {
            return;
        };
        if hovered {
            row.add_css_class("drop-destination");
        } else {
            row.remove_css_class("drop-destination");
        }
        drag_card::mark_target(row.upcast_ref(), hovered);
    }
}

#[cfg(test)]
mod tests;
