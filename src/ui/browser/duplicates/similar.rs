// SPDX-License-Identifier: MIT

//! The Similar photos tab: photos that look nearly the same, beside each other.

use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

use gtk::{gio, glib, prelude::*};

use super::view::wrapping_label;
use crate::{
    assets::icons,
    i18n::tr,
    services::{
        duplicates::{Copy, Progress},
        similar_photos::{self, Report},
    },
    ui::{
        accessibility,
        browser::entry::format_file_size,
        paged::PagedList,
        thumbnail::{ThumbnailSlot, set_thumbnail_or_icon_for_path},
    },
};

const GROUPS: usize = 4;
const PICTURE_SIZE: i32 = 96;
const ICON_SIZE: i32 = 40;
const NAME_CHARS: i32 = 14;

enum Update {
    Progress(Progress),
    Done(Option<Report>),
}

pub(super) struct SimilarView {
    pub(super) widget: gtk::Box,
    trash: gtk::Button,
    root: PathBuf,
    status: gtk::Label,
    list: Rc<PagedList>,
    room: gtk::ScrolledWindow,
    reason: gtk::Label,
    photos: RefCell<Vec<Copy>>,
    chosen: RefCell<HashSet<PathBuf>>,
    started: Cell<bool>,
    cancel: Arc<AtomicBool>,
}

impl SimilarView {
    pub(super) fn new(root: PathBuf, trash: gtk::Button) -> Rc<Self> {
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 10);
        let status = wrapping_label("duplicates-status");
        let note = wrapping_label("duplicates-note");
        note.set_text(&tr(
            "Photos that look nearly the same, such as several shots of one moment. Look before you choose: they are not identical.",
        ));
        let list = PagedList::new(GROUPS, 14);
        let room = gtk::ScrolledWindow::builder()
            .child(&list.rows)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(380)
            .visible(false)
            .build();
        let reason = wrapping_label("duplicates-reason");
        for child in [
            status.upcast_ref::<gtk::Widget>(),
            note.upcast_ref(),
            room.upcast_ref(),
            list.pager.widget.upcast_ref(),
            reason.upcast_ref(),
        ] {
            widget.append(child);
        }
        trash.set_sensitive(false);
        Rc::new(Self {
            widget,
            trash,
            root,
            status,
            list,
            room,
            reason,
            photos: RefCell::default(),
            chosen: RefCell::default(),
            started: Cell::default(),
            cancel: Arc::default(),
        })
    }

    /// Looks through the folder the first time the tab is opened.
    pub(super) fn start(self: &Rc<Self>) {
        if self.started.replace(true) {
            return;
        }
        self.status.set_text(&tr("Looking for files…"));
        let (sender, receiver) = mpsc::channel();
        let (root, cancel) = (self.root.clone(), self.cancel.clone());
        std::thread::spawn(move || {
            let report = similar_photos::scan(&root, &cancel, &mut |step| {
                let _ = sender.send(Update::Progress(step));
            });
            let _ = sender.send(Update::Done(report));
        });
        let weak = Rc::downgrade(self);
        glib::timeout_add_local(Duration::from_millis(100), move || {
            weak.upgrade()
                .map_or(glib::ControlFlow::Break, |view| view.receive(&receiver))
        });
    }

    pub(super) fn stop(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    fn receive(self: &Rc<Self>, receiver: &mpsc::Receiver<Update>) -> glib::ControlFlow {
        let mut latest = None;
        loop {
            match receiver.try_recv() {
                Ok(Update::Progress(step)) => latest = Some(step),
                Ok(Update::Done(report)) => {
                    if let Some(report) = report {
                        self.show(report);
                    }
                    return glib::ControlFlow::Break;
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => return glib::ControlFlow::Break,
            }
        }
        if let Some(step) = latest {
            self.status.set_text(&super::view::progress_text(step));
        }
        glib::ControlFlow::Continue
    }

    fn show(self: &Rc<Self>, report: Report) {
        self.status.set_text(&summary(&report));
        let rows: Vec<gtk::Widget> = report
            .groups
            .iter()
            .map(|group| self.group_widget(group).upcast())
            .collect();
        self.list.show(&rows);
        self.room.set_visible(!rows.is_empty());
        self.photos
            .replace(report.groups.into_iter().flatten().collect());
    }

    fn group_widget(self: &Rc<Self>, photos: &[Copy]) -> gtk::Box {
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 6);
        widget.add_css_class("duplicates-group");
        let heading = gtk::Label::builder()
            .label(strata_core::i18n::count("similar_photos", photos.len()))
            .xalign(0.0)
            .build();
        heading.add_css_class("properties-section-title");
        let tiles = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .column_spacing(10)
            .row_spacing(10)
            .max_children_per_line(12)
            .build();
        for photo in photos {
            tiles.append(&self.tile(photo));
            if let Some(tile) = tiles.last_child() {
                tile.set_focusable(false);
            }
        }
        widget.append(&heading);
        widget.append(&tiles);
        widget
    }

    fn tile(self: &Rc<Self>, photo: &Copy) -> gtk::Box {
        let slot = ThumbnailSlot::new(PICTURE_SIZE);
        let path = photo.path.clone();
        // A page is only mapped when it is turned to.
        slot.connect_map(move |slot| {
            set_thumbnail_or_icon_for_path(slot, &path, icons::PICTURES, ICON_SIZE, PICTURE_SIZE);
        });
        let shown = photo.path.strip_prefix(&self.root).unwrap_or(&photo.path);
        let shown = shown.display().to_string();
        let name = gtk::Label::builder()
            .label(&shown)
            .ellipsize(gtk::pango::EllipsizeMode::Middle)
            .max_width_chars(NAME_CHARS)
            .build();
        let check = gtk::CheckButton::builder().child(&name).build();
        check.add_css_class("form-check");
        accessibility::set_label(&check, &shown);
        let weak = Rc::downgrade(self);
        let path = photo.path.clone();
        check.connect_toggled(move |check| {
            if let Some(view) = weak.upgrade() {
                view.choose(&path, check.is_active());
            }
        });
        let size = gtk::Label::new(Some(&format_file_size(photo.size)));
        size.add_css_class("duplicates-note");
        size.set_xalign(0.0);
        let tile = gtk::Box::new(gtk::Orientation::Vertical, 4);
        tile.append(&slot);
        tile.append(&check);
        tile.append(&size);
        let click = gtk::GestureClick::new();
        click.connect_released(move |_, _, _, _| check.set_active(!check.is_active()));
        slot.add_controller(click);
        tile
    }

    fn choose(&self, path: &Path, chosen: bool) {
        if chosen {
            self.chosen.borrow_mut().insert(path.to_path_buf());
        } else {
            self.chosen.borrow_mut().remove(path);
        }
        self.trash.set_sensitive(!self.chosen.borrow().is_empty());
    }

    /// Passes on the chosen photos that are still as they were seen.
    pub(super) fn confirm(self: &Rc<Self>, trash: impl FnOnce(Vec<PathBuf>) + 'static) {
        let mut chosen = self.photos.borrow().clone();
        chosen.retain(|photo| self.chosen.borrow().contains(&photo.path));
        let wanted = chosen.len();
        self.trash.set_sensitive(false);
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let safe = gio::spawn_blocking(move || {
                chosen.retain(Copy::unchanged);
                chosen.into_iter().map(|photo| photo.path).collect()
            })
            .await
            .unwrap_or_else(|_| Vec::new());
            let Some(view) = weak.upgrade() else {
                return;
            };
            if safe.len() < wanted {
                view.reason.set_text(&tr(
                    "Some files changed since the search and were left alone.",
                ));
            }
            trash(safe);
        });
    }
}

fn summary(report: &Report) -> String {
    let mut text = if report.groups.is_empty() {
        tr("No similar photos found.")
    } else {
        strata_core::i18n::count("similar_sets", report.groups.len())
    };
    if report.truncated {
        text.push(' ');
        text.push_str(&tr(
            "There is more here than one search covers. Search a folder inside this one for the rest.",
        ));
    }
    if report.unreadable > 0 {
        text.push(' ');
        text.push_str(&strata_core::i18n::count("unreadable", report.unreadable));
    }
    text
}

#[cfg(test)]
mod tests;
