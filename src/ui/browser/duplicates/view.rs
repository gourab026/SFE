// SPDX-License-Identifier: MIT

//! The duplicate finder's body: a scan off the interface thread, the groups it
//! found, and which copies the user chose to move to the Trash.

use std::{
    cell::RefCell,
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

use crate::{
    services::duplicates::{self, Group, Progress, Report},
    ui::{browser::entry::format_file_size, controls::form_check_button},
};

enum Update {
    Progress(Progress),
    Done(Option<Report>),
}

pub(super) struct DuplicatesView {
    pub(super) widget: gtk::Box,
    pub(super) trash: gtk::Button,
    root: PathBuf,
    status: gtk::Label,
    groups_box: gtk::Box,
    scroll: gtk::ScrolledWindow,
    reason: gtk::Label,
    groups: RefCell<Vec<Group>>,
    chosen: RefCell<HashSet<PathBuf>>,
    cancel: Arc<AtomicBool>,
}

impl DuplicatesView {
    pub(super) fn new(root: PathBuf, trash: gtk::Button) -> Rc<Self> {
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 10);
        widget.add_css_class("duplicates-body");
        let status = wrapping_label("duplicates-status");
        let note = wrapping_label("duplicates-note");
        note.set_text(&crate::i18n::tr(
            "Hidden files and folders, links and empty files are skipped, and drives mounted inside this folder are not searched.",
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
        let reason = wrapping_label("duplicates-reason");
        for child in [
            status.upcast_ref::<gtk::Widget>(),
            note.upcast_ref(),
            scroll.upcast_ref(),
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
            groups_box,
            scroll,
            reason,
            groups: RefCell::default(),
            chosen: RefCell::default(),
            cancel: Arc::default(),
        })
    }

    /// Starts the scan; the view shows its progress and then the groups.
    pub(super) fn start(self: &Rc<Self>) {
        self.status.set_text(&crate::i18n::tr("Looking for files…"));
        let (sender, receiver) = mpsc::channel();
        let root = self.root.clone();
        let cancel = self.cancel.clone();
        std::thread::spawn(move || {
            let progress_sender = sender.clone();
            let report = duplicates::scan(&root, &cancel, &mut |step| {
                let _ = progress_sender.send(Update::Progress(step));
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
            self.status.set_text(&progress_text(step));
        }
        glib::ControlFlow::Continue
    }

    fn show(self: &Rc<Self>, report: Report) {
        self.status.set_text(&summary_text(&report));
        for group in &report.groups {
            self.groups_box.append(&self.group_widget(group));
        }
        self.scroll.set_visible(!report.groups.is_empty());
        self.groups.replace(report.groups);
    }

    fn group_widget(self: &Rc<Self>, group: &Group) -> gtk::Box {
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 4);
        widget.add_css_class("duplicates-group");
        let heading = gtk::Label::new(Some(&rust_i18n::t!(
            "%{copies} · %{size} each",
            copies = strata_core::i18n::count("copies", group.copies.len()),
            size = format_file_size(group.size)
        )));
        heading.add_css_class("properties-section-title");
        heading.set_xalign(0.0);
        widget.append(&heading);
        for copy in &group.copies {
            let shown = copy.path.strip_prefix(&self.root).unwrap_or(&copy.path);
            let check = form_check_button(&shown.display().to_string());
            let weak = Rc::downgrade(self);
            let path = copy.path.clone();
            check.connect_toggled(move |check| {
                if let Some(view) = weak.upgrade() {
                    view.choose(&path, check.is_active());
                }
            });
            widget.append(&check);
        }
        widget
    }

    fn choose(&self, path: &Path, chosen: bool) {
        if chosen {
            self.chosen.borrow_mut().insert(path.to_path_buf());
        } else {
            self.chosen.borrow_mut().remove(path);
        }
        let every = duplicates::takes_every_copy(&self.groups.borrow(), &self.chosen.borrow());
        self.reason.set_text(&if every {
            crate::i18n::tr("Keep at least one copy of every file.")
        } else {
            String::new()
        });
        self.trash
            .set_sensitive(!every && !self.chosen.borrow().is_empty());
    }

    /// Re-checks the chosen copies and the copies they leave behind, then passes on
    /// the ones still exactly as scanned.
    pub(super) fn confirm(self: &Rc<Self>, trash: impl FnOnce(Vec<PathBuf>) + 'static) {
        let groups = self.groups.borrow().clone();
        let chosen = self.chosen.borrow().clone();
        self.trash.set_sensitive(false);
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let checked = gio::spawn_blocking(move || still_safe(&groups, &chosen)).await;
            let Some(view) = weak.upgrade() else {
                return;
            };
            let (safe, dropped) = checked.unwrap_or_default();
            if dropped {
                view.reason.set_text(&crate::i18n::tr(
                    "Some files changed since the search and were left alone.",
                ));
            }
            trash(safe);
        });
    }
}

/// The chosen copies whose whole group is unchanged, and whether any were dropped.
fn still_safe(groups: &[Group], chosen: &HashSet<PathBuf>) -> (Vec<PathBuf>, bool) {
    let mut safe = Vec::new();
    let mut dropped = false;
    for group in groups {
        let picked: Vec<_> = group
            .copies
            .iter()
            .filter(|copy| chosen.contains(&copy.path))
            .collect();
        if picked.is_empty() {
            continue;
        }
        if group.copies.iter().all(duplicates::Copy::unchanged) && picked.len() < group.copies.len()
        {
            safe.extend(picked.into_iter().map(|copy| copy.path.clone()));
        } else {
            dropped = true;
        }
    }
    (safe, dropped)
}

fn wrapping_label(class: &str) -> gtk::Label {
    let label = gtk::Label::new(None);
    label.add_css_class(class);
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label
}

fn progress_text(step: Progress) -> String {
    match step {
        Progress::Listing { files } => strata_core::i18n::count("files_found", files),
        Progress::Comparing { done, total } => rust_i18n::t!(
            "Comparing files… %{done} of %{total}",
            done = strata_core::i18n::integer(done as u64),
            total = strata_core::i18n::integer(total as u64)
        )
        .into_owned(),
    }
}

fn summary_text(report: &Report) -> String {
    if report.groups.is_empty() {
        return crate::i18n::tr("No duplicate files found.");
    }
    let wasted: u64 = report.groups.iter().map(Group::wasted).sum();
    let mut text = rust_i18n::t!(
        "%{sets}; %{size} can be freed.",
        sets = strata_core::i18n::count("duplicate_sets", report.groups.len()),
        size = format_file_size(wasted)
    )
    .into_owned();
    if report.truncated {
        text.push(' ');
        text.push_str(&crate::i18n::tr(
            "Only the 500 sets that free the most space are shown.",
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
