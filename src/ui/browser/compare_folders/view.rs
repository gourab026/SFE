// SPDX-License-Identifier: MIT

//! The differences between two folders, for the direction the user copies in.

use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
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

use super::CopyBatch;
use crate::{
    i18n::{count, tr},
    model::Location,
    services::{
        PasteItem, TransferConflict,
        folder_compare::{self, Difference, Effect, Report, Side},
    },
    ui::{
        browser::{entry::format_file_size, paths::compact_display_path},
        controls::form_check_button,
    },
};

enum Update {
    Checked(usize),
    Done(std::io::Result<Option<Report>>),
}

pub(super) struct FoldersView {
    pub(super) widget: gtk::Box,
    folders: [PathBuf; 2],
    copy: gtk::Button,
    route: gtk::Label,
    swap: gtk::Button,
    status: gtk::Label,
    list: gtk::Box,
    scroll: gtk::ScrolledWindow,
    note: gtk::Label,
    from: Cell<Side>,
    report: RefCell<Report>,
    /// The rows shown, by their place in the report.
    checks: RefCell<Vec<(usize, gtk::CheckButton)>>,
    cancel: Arc<AtomicBool>,
}

impl Drop for FoldersView {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

fn wrapping_label(class: &str) -> gtk::Label {
    let label = gtk::Label::new(None);
    label.add_css_class(class);
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    label
}

impl FoldersView {
    pub(super) fn new(folders: [PathBuf; 2], copy: gtk::Button) -> Rc<Self> {
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 10);
        widget.add_css_class("duplicates-body");
        let route = wrapping_label("duplicates-status");
        route.set_hexpand(true);
        let swap = gtk::Button::with_label(&tr("Swap"));
        swap.add_css_class("action-dialog-cancel");
        swap.set_valign(gtk::Align::Center);
        let direction = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        direction.append(&route);
        direction.append(&swap);
        let status = wrapping_label("duplicates-note");
        let list = gtk::Box::new(gtk::Orientation::Vertical, 4);
        let scroll = gtk::ScrolledWindow::builder()
            .child(&list)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(340)
            .visible(false)
            .build();
        let note = wrapping_label("duplicates-note");
        for child in [
            direction.upcast_ref::<gtk::Widget>(),
            status.upcast_ref(),
            scroll.upcast_ref(),
            note.upcast_ref(),
        ] {
            widget.append(child);
        }
        copy.set_sensitive(false);
        let view = Rc::new(Self {
            widget,
            folders,
            copy,
            route,
            swap,
            status,
            list,
            scroll,
            note,
            from: Cell::new(Side::Left),
            report: RefCell::default(),
            checks: RefCell::default(),
            cancel: Arc::default(),
        });
        let weak = Rc::downgrade(&view);
        view.swap.connect_clicked(move |_| {
            if let Some(view) = weak.upgrade() {
                view.from.set(view.from.get().other());
                view.show_direction();
                view.show_differences();
            }
        });
        view.show_direction();
        view
    }

    pub(super) fn start(self: &Rc<Self>) {
        self.status.set_text(&tr("Comparing…"));
        let (sender, receiver) = mpsc::channel();
        let (folders, cancel) = (self.folders.clone(), self.cancel.clone());
        std::thread::spawn(move || {
            let [left, right] = &folders;
            let result = if folder_compare::overlap(left, right) {
                Err(std::io::ErrorKind::InvalidInput.into())
            } else {
                folder_compare::compare([left, right], &cancel, &mut |checked| {
                    let _ = sender.send(Update::Checked(checked));
                })
            };
            let _ = sender.send(Update::Done(result));
        });
        let weak = Rc::downgrade(self);
        glib::timeout_add_local(Duration::from_millis(100), move || {
            weak.upgrade()
                .map_or(glib::ControlFlow::Break, |view| view.receive(&receiver))
        });
    }

    fn receive(self: &Rc<Self>, receiver: &mpsc::Receiver<Update>) -> glib::ControlFlow {
        for update in receiver.try_iter() {
            match update {
                Update::Checked(checked) => self.status.set_text(&rust_i18n::t!(
                    "Comparing… %{items}",
                    items = count("items", checked)
                )),
                Update::Done(result) => {
                    self.finish(result);
                    return glib::ControlFlow::Break;
                }
            }
        }
        glib::ControlFlow::Continue
    }

    fn finish(self: &Rc<Self>, result: std::io::Result<Option<Report>>) {
        match result {
            Ok(Some(report)) => {
                self.report.replace(report);
                self.show_differences();
            }
            Ok(None) => {}
            Err(error) if error.kind() == std::io::ErrorKind::InvalidInput => self
                .status
                .set_text(&tr("One of these folders is inside the other.")),
            Err(error) => {
                tracing::warn!(%error, "folders could not be compared");
                self.status.set_text(&tr("This folder could not be read."));
            }
        }
    }

    fn folder(&self, side: Side) -> &Path {
        &self.folders[side as usize]
    }

    fn show_direction(&self) {
        let shown = |side| compact_display_path(&Location::local(self.folder(side)));
        self.route.set_text(&rust_i18n::t!(
            "From %{source} to %{destination}",
            source = shown(self.from.get()),
            destination = shown(self.from.get().other())
        ));
    }

    /// Everything new and everything newer is chosen; replacing a newer file takes a click.
    fn show_differences(self: &Rc<Self>) {
        while let Some(row) = self.list.first_child() {
            self.list.remove(&row);
        }
        let report = self.report.borrow();
        let from = self.from.get();
        let mut checks = Vec::new();
        for (index, difference) in report.differences.iter().enumerate() {
            let Some(effect) = difference.effect(from) else {
                continue;
            };
            let (row, check) = difference_row(difference, effect, from);
            let weak = Rc::downgrade(self);
            check.connect_toggled(move |_| {
                if let Some(view) = weak.upgrade() {
                    view.refresh_copy();
                }
            });
            self.list.append(&row);
            checks.push((index, check));
        }
        let left_alone = report.differences.len() - checks.len();
        self.status.set_text(&if checks.is_empty() {
            tr("Nothing to copy in this direction.")
        } else {
            count("differences", checks.len())
        });
        self.scroll.set_visible(!checks.is_empty());
        self.note.set_text(&notes(&report, left_alone));
        self.checks.replace(checks);
        self.refresh_copy();
    }

    fn refresh_copy(&self) {
        let any = self
            .checks
            .borrow()
            .iter()
            .any(|(_, check)| check.is_active());
        self.copy.set_sensitive(any);
    }

    fn chosen(&self) -> Vec<Difference> {
        let report = self.report.borrow();
        self.checks
            .borrow()
            .iter()
            .filter(|(_, check)| check.is_active())
            .map(|(index, _)| report.differences[*index].clone())
            .collect()
    }

    /// Passes on the chosen items that are still as they were compared. When some are
    /// not, the window stays open and compares again.
    pub(super) fn confirm(self: &Rc<Self>, copy: impl FnOnce(Vec<CopyBatch>) + 'static) {
        let (chosen, folders) = (self.chosen(), self.folders.clone());
        self.copy.set_sensitive(false);
        let from = self.from.get();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let checked = gio::spawn_blocking(move || {
                let [left, right] = &folders;
                chosen
                    .iter()
                    .all(|difference| difference.unchanged([left, right]))
                    .then(|| batches(&chosen, &folders, from))
            })
            .await;
            let Some(view) = weak.upgrade() else {
                return;
            };
            if let Ok(Some(batches)) = checked {
                copy(batches);
            } else {
                view.scroll.set_visible(false);
                view.note.set_text(&tr(
                    "Some files changed meanwhile, so the folders are compared again.",
                ));
                view.start();
            }
        });
    }
}

/// Groups the chosen items by the folder they go to, parents before what is in them.
fn batches(chosen: &[Difference], folders: &[PathBuf; 2], from: Side) -> Vec<CopyBatch> {
    let source = &folders[from as usize];
    let target = &folders[from.other() as usize];
    let mut batches: BTreeMap<PathBuf, Vec<PasteItem>> = BTreeMap::new();
    for difference in chosen {
        let Some(effect) = difference.effect(from) else {
            continue;
        };
        let parent = difference.path.parent().unwrap_or(Path::new(""));
        batches
            .entry(target.join(parent))
            .or_default()
            .push(PasteItem {
                source: Location::local(source.join(&difference.path)),
                conflict: if effect == Effect::Adds {
                    TransferConflict::FailIfExists
                } else {
                    TransferConflict::ReplaceExisting
                },
                target_name: None,
            });
    }
    batches
        .into_iter()
        .map(|(folder, items)| (Location::local(folder), items))
        .collect()
}

fn difference_row(
    difference: &Difference,
    effect: Effect,
    from: Side,
) -> (gtk::Box, gtk::CheckButton) {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let mut name = difference.path.display().to_string();
    if difference.is_directory {
        name.push('/');
    }
    let check = form_check_button(&name);
    check.set_hexpand(true);
    check.set_active(effect != Effect::ReplacesNewer);
    if let Some(label) = check.last_child().and_downcast::<gtk::Label>() {
        label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        label.set_xalign(0.0);
    }
    let what = tr(match effect {
        Effect::Adds => "New",
        Effect::ReplacesOlder => "Replaces an older file",
        Effect::ReplacesNewer => "Replaces a newer file",
    });
    let detail = gtk::Label::new(Some(&if difference.is_directory {
        what
    } else {
        format!("{what} · {}", format_file_size(difference.bytes(from)))
    }));
    detail.add_css_class(if effect == Effect::ReplacesNewer {
        "duplicates-reason"
    } else {
        "duplicates-note"
    });
    row.append(&check);
    row.append(&detail);
    (row, check)
}

fn notes(report: &Report, left_alone: usize) -> String {
    let mut notes = Vec::new();
    if report.truncated {
        notes.push(tr("Only the first 1000 differences are shown."));
    }
    if left_alone > 0 {
        notes.push(count("only_in_destination", left_alone));
    }
    if report.clashes > 0 {
        notes.push(count("type_clashes", report.clashes));
    }
    if report.unreadable > 0 {
        notes.push(count("unreadable", report.unreadable));
    }
    notes.join(" ")
}
