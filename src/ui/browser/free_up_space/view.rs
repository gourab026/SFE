// SPDX-License-Identifier: MIT

//! The Free up space body: a scan off the interface thread, what it found in
//! each group, and which items the user chose.

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, SystemTime},
};

use gtk::{gio, glib, prelude::*};

use crate::{
    services::cleanup::{self, Item, Kind, Report, Roots},
    ui::{
        browser::entry::format_file_size, controls::form_check_button, drive_summary,
        settings::abbreviate_home,
    },
    util::{DateDisplay, modified_date_for_seconds},
};

enum Update {
    Progress(usize),
    Done(Option<Report>),
}

pub(super) struct FreeUpSpaceView {
    pub(super) widget: gtk::Box,
    pub(super) trash: gtk::Button,
    pub(super) empty_trash: gtk::Button,
    status: gtk::Label,
    groups_box: gtk::Box,
    scroll: gtk::ScrolledWindow,
    total: gtk::Label,
    reason: gtk::Label,
    items: RefCell<Vec<Item>>,
    chosen: RefCell<Vec<PathBuf>>,
    cancel: Arc<AtomicBool>,
}

impl FreeUpSpaceView {
    pub(super) fn new(trash: gtk::Button) -> Rc<Self> {
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 10);
        widget.add_css_class("duplicates-body");
        let status = wrapping_label("duplicates-status");
        let note = wrapping_label("duplicates-note");
        note.set_text(&crate::i18n::tr(
            "Nothing is chosen for you. Chosen items go to the Trash, where you can restore them; the space is freed when you empty the Trash.",
        ));
        let groups_box = gtk::Box::new(gtk::Orientation::Vertical, 14);
        let scroll = gtk::ScrolledWindow::builder()
            .child(&groups_box)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(380)
            .visible(false)
            .build();
        // Always shown, empty when there is nothing to say, so the dialog never jumps.
        let total = wrapping_label("duplicates-status");
        let reason = wrapping_label("duplicates-reason");
        for child in [
            status.upcast_ref::<gtk::Widget>(),
            note.upcast_ref(),
            scroll.upcast_ref(),
            total.upcast_ref(),
            reason.upcast_ref(),
        ] {
            widget.append(child);
        }
        trash.set_sensitive(false);
        let empty_trash = gtk::Button::with_label(&crate::i18n::tr("Empty Trash…"));
        empty_trash.add_css_class("action-dialog-cancel");
        empty_trash.set_halign(gtk::Align::Start);
        Rc::new(Self {
            widget,
            trash,
            empty_trash,
            status,
            groups_box,
            scroll,
            total,
            reason,
            items: RefCell::default(),
            chosen: RefCell::default(),
            cancel: Arc::default(),
        })
    }

    /// Starts the scan; the view shows its progress and then what it found.
    pub(super) fn start(self: &Rc<Self>, roots: Roots) {
        self.status
            .set_text(&crate::i18n::tr("Looking through your home folder…"));
        let (sender, receiver) = mpsc::channel();
        let cancel = self.cancel.clone();
        std::thread::spawn(move || {
            let progress_sender = sender.clone();
            let report = cleanup::scan(&roots, SystemTime::now(), &cancel, &mut |found| {
                let _ = progress_sender.send(Update::Progress(found));
            });
            let _ = sender.send(Update::Done(report));
        });
        let weak = Rc::downgrade(self);
        glib::timeout_add_local(Duration::from_millis(100), move || {
            let Some(view) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            view.receive(&receiver)
        });
    }

    pub(super) fn stop(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    fn receive(self: &Rc<Self>, receiver: &mpsc::Receiver<Update>) -> glib::ControlFlow {
        let mut latest = None;
        loop {
            match receiver.try_recv() {
                Ok(Update::Progress(found)) => latest = Some(found),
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
        if let Some(found) = latest {
            self.status.set_text(&rust_i18n::t!(
                "Looking through your home folder… %{count} so far",
                count = strata_core::i18n::integer(found as u64)
            ));
        }
        glib::ControlFlow::Continue
    }

    pub(super) fn show(self: &Rc<Self>, report: Report) {
        self.status.set_text(&summary_text(&report));
        drive_summary::note_clean_up(report.items.iter().map(|item| item.size).sum());
        for kind in [
            Kind::Thumbnails,
            Kind::AppCache,
            Kind::OldDownload,
            Kind::ProjectFolder,
        ] {
            let items: Vec<&Item> = report.of(kind).collect();
            if !items.is_empty() {
                self.groups_box.append(&self.group_widget(kind, &items));
            }
        }
        if report.trash_size > 0 {
            self.groups_box
                .append(&self.trash_widget(report.trash_size));
        }
        if !report.skipped.is_empty() {
            let skipped = wrapping_label("duplicates-note");
            skipped.set_text(&crate::i18n::tr(
                "Some folders were skipped because they are links or are outside your home folder.",
            ));
            self.groups_box.append(&skipped);
        }
        self.scroll
            .set_visible(self.groups_box.first_child().is_some());
        self.items.replace(report.items);
    }

    fn group_widget(self: &Rc<Self>, kind: Kind, items: &[&Item]) -> gtk::Box {
        let (title, about) = group_text(kind);
        let widget = section(title, &about);
        for item in items {
            let check = form_check_button(&item_text(item));
            if let Some(label) = check.last_child().and_downcast::<gtk::Label>() {
                label.set_wrap(true);
                label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            }
            let weak = Rc::downgrade(self);
            let path = item.path.clone();
            check.connect_toggled(move |check| {
                if let Some(view) = weak.upgrade() {
                    view.choose(&path, check.is_active());
                }
            });
            widget.append(&check);
        }
        widget
    }

    fn trash_widget(&self, size: u64) -> gtk::Box {
        let widget = section(
            "Trash",
            &rust_i18n::t!("%{size} in the Trash.", size = format_file_size(size)),
        );
        widget.append(&self.empty_trash);
        widget
    }

    fn choose(&self, path: &Path, chosen: bool) {
        {
            let mut list = self.chosen.borrow_mut();
            list.retain(|kept| kept != path);
            if chosen {
                list.push(path.to_path_buf());
            }
        }
        let list = self.chosen.borrow();
        let total: u64 = self
            .items
            .borrow()
            .iter()
            .filter(|item| list.contains(&item.path))
            .map(|item| item.size)
            .sum();
        self.total.set_text(&if list.is_empty() {
            String::new()
        } else {
            rust_i18n::t!("Chosen: %{size}", size = format_file_size(total)).into_owned()
        });
        self.trash.set_sensitive(!list.is_empty());
    }

    /// Re-checks the chosen items, then passes on the ones still exactly as scanned.
    pub(super) fn confirm(self: &Rc<Self>, trash: impl FnOnce(Vec<PathBuf>) + 'static) {
        let items = self.items.borrow().clone();
        let chosen = self.chosen.borrow().clone();
        self.trash.set_sensitive(false);
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let checked = gio::spawn_blocking(move || cleanup::still_safe(&items, &chosen)).await;
            let Some(view) = weak.upgrade() else {
                return;
            };
            let (safe, dropped) = checked.unwrap_or_default();
            let cleaned = view
                .items
                .borrow()
                .iter()
                .filter(|item| safe.contains(&item.path))
                .map(|item| item.size)
                .sum();
            drive_summary::note_cleaned(cleaned);
            if dropped {
                view.reason.set_text(&crate::i18n::tr(
                    "Some items changed since the search and were left alone.",
                ));
            }
            trash(safe);
        });
    }
}

fn section(title: &str, about: &str) -> gtk::Box {
    let widget = gtk::Box::new(gtk::Orientation::Vertical, 4);
    widget.add_css_class("duplicates-group");
    let heading = gtk::Label::new(Some(&crate::i18n::tr(title)));
    heading.add_css_class("properties-section-title");
    heading.set_xalign(0.0);
    let description = wrapping_label("duplicates-note");
    description.set_text(about);
    widget.append(&heading);
    widget.append(&description);
    widget
}

fn group_text(kind: Kind) -> (&'static str, String) {
    let (title, about) = match kind {
        Kind::Thumbnails => (
            "Thumbnails",
            "Small previews of pictures and videos. They are made again when needed.",
        ),
        Kind::AppCache => (
            "App caches",
            "Files apps keep to start faster. Close an app before moving its cache.",
        ),
        Kind::OldDownload => (
            "Old downloads",
            "Not changed in 90 days. Look at each one: this can include documents and photos.",
        ),
        Kind::ProjectFolder => (
            "Project folders",
            "Made again by the next install or build. This can take time and need the internet.",
        ),
    };
    (title, crate::i18n::tr(about))
}

fn item_text(item: &Item) -> String {
    let name = item
        .path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let size = if item.at_least {
        rust_i18n::t!("at least %{size}", size = format_file_size(item.size)).into_owned()
    } else {
        format_file_size(item.size)
    };
    let mut parts = vec![name, size];
    if let Some(project) = &item.project {
        parts.insert(0, abbreviate_home(project));
        parts.push(changed_text(item.changed));
    }
    if matches!(item.kind, Kind::AppCache | Kind::ProjectFolder) && item.in_use {
        parts.push(crate::i18n::tr("in use"));
    }
    parts.join(" · ")
}

fn changed_text(changed: SystemTime) -> String {
    let seconds = changed
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64);
    rust_i18n::t!(
        "last changed %{date}",
        date = modified_date_for_seconds(seconds, DateDisplay::Preferred)
    )
    .into_owned()
}

fn summary_text(report: &Report) -> String {
    let total: u64 = report.items.iter().map(|item| item.size).sum();
    if report.items.is_empty() {
        return crate::i18n::tr("Nothing to clean up.");
    }
    rust_i18n::t!(
        "Found %{size} you can move to the Trash.",
        size = format_file_size(total)
    )
    .into_owned()
}

fn wrapping_label(class: &str) -> gtk::Label {
    let label = gtk::Label::new(None);
    label.add_css_class(class);
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label
}

#[cfg(test)]
mod tests;
