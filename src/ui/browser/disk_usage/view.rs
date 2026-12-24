// SPDX-License-Identifier: MIT

//! The measured folders, shown one level at a time with the largest items first.

use std::{
    cell::RefCell,
    ffi::OsString,
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

use gtk::{glib, prelude::*};

use crate::{
    assets::icons,
    i18n::{count, percent, tr},
    model::Location,
    services::disk_usage::{self, Item, Progress, Report, shown_name},
    ui::browser::{
        entry::{format_file_size, icon_for_name},
        paths::compact_display_path,
    },
};

const MAX_ROWS: usize = 200;

enum Update {
    Progress(Progress),
    Done(std::io::Result<Option<Report>>),
}

/// Leaves the dialog for a folder, or for the folder of a file.
type Leave = Box<dyn Fn(Location, bool)>;

pub(super) struct UsageView {
    pub(super) widget: gtk::Box,
    root: PathBuf,
    title: gtk::Label,
    status: gtk::Label,
    up: gtk::Button,
    list: gtk::Box,
    scroll: gtk::ScrolledWindow,
    report: RefCell<Option<Report>>,
    /// The folder shown, as the names below the root.
    shown: RefCell<Vec<OsString>>,
    leave: Leave,
    cancel: Arc<AtomicBool>,
}

impl Drop for UsageView {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl UsageView {
    pub(super) fn new(
        root: PathBuf,
        title: gtk::Label,
        leave: impl Fn(Location, bool) + 'static,
    ) -> Rc<Self> {
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 8);
        widget.add_css_class("duplicates-body");
        let status = gtk::Label::new(None);
        status.add_css_class("duplicates-status");
        status.set_xalign(0.0);
        status.set_wrap(true);
        let up = usage_row(icons::ARROW_UP, &tr("Up one folder"));
        up.set_visible(false);
        let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let scroll = gtk::ScrolledWindow::builder()
            .child(&list)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .min_content_height(320)
            .max_content_height(380)
            .build();
        widget.append(&status);
        widget.append(&up);
        widget.append(&scroll);
        let view = Rc::new(Self {
            widget,
            root,
            title,
            status,
            up,
            list,
            scroll,
            report: RefCell::default(),
            shown: RefCell::default(),
            leave: Box::new(leave),
            cancel: Arc::default(),
        });
        let weak = Rc::downgrade(&view);
        view.up.connect_clicked(move |_| {
            if let Some(view) = weak.upgrade() {
                view.shown.borrow_mut().pop();
                view.show_folder();
            }
        });
        view
    }

    pub(super) fn start(self: &Rc<Self>) {
        self.status.set_text(&tr("Measuring…"));
        let (sender, receiver) = mpsc::channel();
        let (root, cancel) = (self.root.clone(), self.cancel.clone());
        std::thread::spawn(move || {
            let result = disk_usage::scan(&root, &cancel, &mut |step| {
                let _ = sender.send(Update::Progress(step));
            });
            let _ = sender.send(Update::Done(result));
        });
        let weak = Rc::downgrade(self);
        glib::timeout_add_local(Duration::from_millis(100), move || {
            weak.upgrade()
                .map_or(glib::ControlFlow::Break, |view| view.receive(&receiver))
        });
    }

    fn receive(self: &Rc<Self>, receiver: &mpsc::Receiver<Update>) -> glib::ControlFlow {
        let mut latest = None;
        for update in receiver.try_iter() {
            match update {
                Update::Progress(step) => latest = Some(step),
                Update::Done(result) => {
                    self.finish(result);
                    return glib::ControlFlow::Break;
                }
            }
        }
        if let Some(step) = latest {
            self.status.set_text(&rust_i18n::t!(
                "Measuring… %{size} in %{files}",
                size = format_file_size(step.bytes),
                files = count("files", step.files)
            ));
        }
        glib::ControlFlow::Continue
    }

    fn finish(self: &Rc<Self>, result: std::io::Result<Option<Report>>) {
        match result {
            Ok(Some(report)) => {
                self.status.set_text(&summary(&report));
                self.report.replace(Some(report));
                self.show_folder();
            }
            Ok(None) => {}
            Err(error) => {
                tracing::warn!(%error, "disk usage could not be measured");
                self.status.set_text(&tr("This folder could not be read."));
            }
        }
    }

    fn show_folder(self: &Rc<Self>) {
        while let Some(row) = self.list.first_child() {
            self.list.remove(&row);
        }
        self.title
            .set_text(&compact_display_path(&Location::local(self.path())));
        self.up.set_visible(!self.shown.borrow().is_empty());
        let report = self.report.borrow();
        let Some(folder) = report
            .as_ref()
            .and_then(|report| report.root.at(&self.shown.borrow()))
        else {
            return;
        };
        for item in folder.items.iter().take(MAX_ROWS) {
            self.list.append(&self.item_row(item, folder.bytes));
        }
        let hidden = folder.items.iter().skip(MAX_ROWS);
        let (others, bytes) = hidden.fold(
            (folder.smaller.count, folder.smaller.bytes),
            |(count, bytes), item| (count + 1, bytes + item.bytes),
        );
        if others > 0 {
            let row = usage_row(icon_for_name(""), &count("smaller_items", others));
            fill_row(&row, bytes, folder.bytes);
            row.set_sensitive(false);
            self.list.append(&row);
        }
        self.scroll.vadjustment().set_value(0.0);
        let first = self.list.first_child();
        if self.up.is_visible() {
            self.up.grab_focus();
        } else if let Some(first) = first {
            first.grab_focus();
        }
    }

    fn item_row(self: &Rc<Self>, item: &Item, total: u64) -> gtk::Button {
        let name = shown_name(&item.name);
        let icon = if item.is_directory {
            icons::FOLDER
        } else {
            icon_for_name(&name)
        };
        let row = usage_row(icon, &name);
        fill_row(&row, item.bytes, total);
        let weak = Rc::downgrade(self);
        let (name, is_directory) = (item.name.clone(), item.is_directory);
        row.connect_clicked(move |_| {
            let Some(view) = weak.upgrade() else {
                return;
            };
            if is_directory {
                view.shown.borrow_mut().push(name.clone());
                view.show_folder();
            } else {
                (view.leave)(Location::local(view.path().join(&name)), true);
            }
        });
        row
    }

    fn path(&self) -> PathBuf {
        let mut path = self.root.clone();
        path.extend(self.shown.borrow().iter());
        path
    }

    pub(super) fn open_folder(&self) {
        (self.leave)(Location::local(self.path()), false);
    }
}

fn usage_row(icon: &str, name: &str) -> gtk::Button {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    content.append(&crate::assets::file_icon(icon, 16));
    let label = gtk::Label::new(Some(name));
    label.set_xalign(0.0);
    label.set_hexpand(true);
    label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    content.append(&label);
    let row = gtk::Button::builder().child(&content).build();
    row.add_css_class("disk-usage-row");
    row
}

fn fill_row(row: &gtk::Button, bytes: u64, total: u64) {
    let Some(content) = row.child().and_downcast::<gtk::Box>() else {
        return;
    };
    let share = bytes as f64 / total.max(1) as f64;
    let bar = crate::ui::disk_space::usage_bar();
    bar.set_value(share.clamp(0.0, 1.0));
    bar.set_valign(gtk::Align::Center);
    bar.set_size_request(110, -1);
    let size = gtk::Label::new(Some(&format_file_size(bytes)));
    size.set_width_chars(9);
    size.set_xalign(1.0);
    let portion = gtk::Label::new(Some(&percent((share * 100.0).round() as usize)));
    portion.set_width_chars(5);
    portion.set_xalign(1.0);
    portion.add_css_class("undo-history-status");
    content.append(&crate::ui::block_bar::with_blocks(&bar));
    content.append(&size);
    content.append(&portion);
}

fn summary(report: &Report) -> String {
    let mut text = rust_i18n::t!(
        "%{size} in %{files}, hidden ones included.",
        size = format_file_size(report.root.bytes),
        files = count("files", report.files)
    )
    .into_owned();
    if report.other_drives > 0 {
        text.push(' ');
        text.push_str(&tr("Other drives inside it are not counted."));
    }
    if report.unreadable > 0 {
        text.push(' ');
        text.push_str(&count("unreadable", report.unreadable));
    }
    text
}

#[cfg(test)]
mod tests;
