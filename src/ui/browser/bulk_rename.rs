// SPDX-License-Identifier: MIT
//! Renames several selected items at once: find and replace, optional
//! numbers, a live preview, then one rename after another. One undo reverts
//! the whole batch, and a failure stops the rest.

use std::cell::{Cell, RefCell};
use std::collections::{HashSet, VecDeque};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};

use crate::app::bulk_rename::{PlannedName, RenameRule, plan_from, shown};
use crate::model::FileEntry;
use crate::services::OperationRequestId;
use crate::ui::browser::ViewState;
use crate::ui::browser::entry::item_count_label;
use crate::ui::controls::{form_check_button, form_entry, form_label, modal_layout};
use crate::ui::modal::{
    ModalHost, close_on_escape, dismiss_modal_layer, modal_layer, remember_modal_focus,
    show_error_dialog, submit_on_enter,
};

mod from_text;

const PREVIEW_HEIGHT: i32 = 220;
/// Every keystroke draws the preview again.
const PREVIEW_ROWS: usize = 200;
const BUSY_RETRIES: u32 = 25;

/// Renames still to start, and the one in flight.
#[derive(Default)]
pub(super) struct Run {
    pending: VecDeque<(FileEntry, String)>,
    current: Option<OperationRequestId>,
    current_name: String,
    starting: bool,
    done: usize,
    total: usize,
}

/// What the dialog needs to redraw its preview and enable Rename.
struct Form {
    names: Vec<String>,
    folder: RefCell<Option<HashSet<String>>>,
    /// The text in each picture, once it was read.
    texts: RefCell<Vec<Option<String>>>,
    uses_text: Cell<bool>,
    find: gtk::Entry,
    replace: gtk::Entry,
    number: gtk::CheckButton,
    preview: gtk::Box,
    confirm: gtk::Button,
}

impl Form {
    fn rule(&self) -> RenameRule {
        RenameRule {
            find: self.find.text().to_string(),
            replace: self.replace.text().to_string(),
            number: self.number.is_active(),
        }
    }

    fn planned(&self) -> Option<Vec<PlannedName>> {
        let folder = self.folder.borrow();
        let folder = folder.as_ref()?;
        let bases = self.bases(folder);
        Some(plan_from(&self.names, &bases, folder, &self.rule()))
    }

    fn refresh(&self) {
        while let Some(child) = self.preview.first_child() {
            self.preview.remove(&child);
        }
        let planned = self.planned();
        let rows = planned.as_ref().map_or_else(
            || (0..self.names.len().min(PREVIEW_ROWS)).collect(),
            |planned| shown(planned, PREVIEW_ROWS),
        );
        for index in &rows {
            let outcome = planned.as_ref().and_then(|planned| planned.get(*index));
            self.preview
                .append(&preview_row(&self.names[*index], outcome));
        }
        if self.names.len() > rows.len() {
            let more = crate::i18n::count("more_items", self.names.len() - rows.len());
            self.preview.append(&form_label(&more));
        }
        let ready = planned.is_some_and(|planned| {
            !planned.iter().any(PlannedName::blocks)
                && planned
                    .iter()
                    .any(|name| matches!(name, PlannedName::New(_)))
        });
        self.confirm.set_sensitive(ready);
    }
}

fn preview_row(name: &str, outcome: Option<&PlannedName>) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Vertical, 2);
    row.add_css_class("bulk-rename-row");
    let (shown, detail, error) = match outcome {
        Some(PlannedName::New(new)) => (new.clone(), Some(name.to_owned()), false),
        Some(PlannedName::Invalid(message)) => {
            (name.to_owned(), Some(crate::i18n::tr(message)), true)
        }
        Some(PlannedName::Taken(new)) => (
            new.clone(),
            Some(crate::i18n::tr("Name already taken")),
            true,
        ),
        Some(PlannedName::Unchanged) | None => (name.to_owned(), None, false),
    };
    let title = gtk::Label::new(Some(&shown));
    title.set_xalign(0.0);
    title.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    if outcome.is_none_or(|outcome| matches!(outcome, PlannedName::Unchanged)) {
        title.add_css_class("bulk-rename-unchanged");
    }
    row.append(&title);
    if let Some(detail) = detail {
        let label = gtk::Label::new(Some(&detail));
        label.set_xalign(0.0);
        label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        label.add_css_class(if error {
            "form-field-error"
        } else {
            "bulk-rename-original"
        });
        row.append(&label);
    }
    row
}

/// Every name in the folder, hidden ones included, so no rename can take one.
async fn folder_names(folder: gio::File) -> Option<HashSet<String>> {
    let children = folder
        .enumerate_children_future(
            gio::FILE_ATTRIBUTE_STANDARD_NAME,
            gio::FileQueryInfoFlags::NOFOLLOW_SYMLINKS,
            glib::Priority::DEFAULT,
        )
        .await
        .ok()?;
    let mut names = HashSet::new();
    loop {
        let batch = children
            .next_files_future(256, glib::Priority::DEFAULT)
            .await
            .ok()?;
        if batch.is_empty() {
            return Some(names);
        }
        names.extend(
            batch
                .iter()
                .filter_map(|info| info.name().to_str().map(str::to_owned)),
        );
    }
}

fn entry_name(entry: &FileEntry) -> Option<String> {
    entry.native_name.to_str().map(str::to_owned)
}

/// Same folder, and names the planner can read, so preview and disk agree.
fn renameable_together(entries: &[FileEntry]) -> bool {
    entries.iter().all(|entry| entry_name(entry).is_some()) && shares_one_folder(entries)
}

fn shares_one_folder(entries: &[FileEntry]) -> bool {
    let first = entries.first().and_then(|entry| entry.location.parent());
    first.is_some() && entries.iter().all(|entry| entry.location.parent() == first)
}

impl ViewState {
    /// Opens the dialog for two or more items in one folder; otherwise false.
    pub(super) fn show_bulk_rename_dialog(self: &Rc<Self>, entries: Vec<FileEntry>) -> bool {
        if entries.len() < 2
            || !renameable_together(&entries)
            || self.bulk_rename.borrow().is_some()
        {
            return false;
        }
        let Some(ModalHost {
            overlay: window_overlay,
            blurred_root,
        }) = ModalHost::blurred_for(&self.overlay)
        else {
            return false;
        };
        let title = rust_i18n::t!("Rename %{value1}", value1 = item_count_label(entries.len()))
            .into_owned();
        let layout = modal_layout(
            crate::assets::icons::PENCIL,
            &title,
            "",
            &crate::i18n::tr("Rename"),
        );
        let layer = modal_layer(&layout.content, &window_overlay, blurred_root.clone(), None);
        remember_modal_focus(&layer, &window_overlay);
        window_overlay.add_overlay(&layer);
        let dismiss: Rc<dyn Fn()> = Rc::new({
            let layer = layer.clone();
            let overlay = window_overlay.clone();
            move || dismiss_modal_layer(&layer, &overlay, blurred_root.as_ref())
        });
        for button in [&layout.cancel, &layout.close] {
            let dismiss = dismiss.clone();
            button.connect_clicked(move |_| dismiss());
        }
        let escape = dismiss.clone();
        close_on_escape(&layer, move || escape());

        let form = Rc::new(self.bulk_rename_form(&layout.body, layout.confirm.clone(), &entries));
        from_text::append(&layout.body, &form, &entries);
        form.refresh();
        for field in [&form.find, &form.replace] {
            let weak = Rc::downgrade(&form);
            field.connect_changed(move |_| {
                if let Some(form) = weak.upgrade() {
                    form.refresh();
                }
            });
        }
        let weak = Rc::downgrade(&form);
        form.number.connect_toggled(move |_| {
            if let Some(form) = weak.upgrade() {
                form.refresh();
            }
        });
        let folder = entries[0]
            .location
            .parent()
            .map(|parent| crate::adapters::gio_file_for_location(&parent));
        if let Some(folder) = folder {
            let loading = Rc::downgrade(&form);
            glib::MainContext::default().spawn_local(async move {
                let names = folder_names(folder).await;
                if let Some(form) = loading.upgrade() {
                    *form.folder.borrow_mut() = names;
                    form.refresh();
                }
            });
        }

        let state = Rc::downgrade(self);
        let confirming = form.clone();
        layout.confirm.connect_clicked(move |_| {
            let Some(planned) = confirming.planned() else {
                return;
            };
            if planned.iter().any(PlannedName::blocks) {
                return;
            }
            let renames: VecDeque<(FileEntry, String)> = entries
                .iter()
                .cloned()
                .zip(planned)
                .filter_map(|(entry, planned)| match planned {
                    PlannedName::New(name) => Some((entry, name)),
                    _ => None,
                })
                .collect();
            dismiss();
            if let Some(state) = state.upgrade() {
                state.start_bulk_rename(renames);
            }
        });
        submit_on_enter(&layout.body, &layout.confirm);
        form.find.grab_focus();
        true
    }

    fn bulk_rename_form(
        &self,
        body: &gtk::Box,
        confirm: gtk::Button,
        entries: &[FileEntry],
    ) -> Form {
        let find = form_entry();
        let replace = form_entry();
        let number = form_check_button(&crate::i18n::tr("Add numbers"));
        for (text, field) in [("Find", &find), ("Replace with", &replace)] {
            let label = form_label(&crate::i18n::tr(text));
            crate::ui::accessibility::set_labelled_by(field, &[label.upcast_ref()]);
            body.append(&label);
            body.append(field);
        }
        body.append(&number);
        let preview = gtk::Box::new(gtk::Orientation::Vertical, 6);
        preview.add_css_class("bulk-rename-preview");
        let scroller = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .max_content_height(PREVIEW_HEIGHT)
            .propagate_natural_height(true)
            .child(&preview)
            .build();
        body.append(&form_label(&crate::i18n::tr("Preview")));
        body.append(&scroller);
        Form {
            names: entries.iter().filter_map(entry_name).collect(),
            folder: RefCell::new(None),
            texts: RefCell::new(vec![None; entries.len()]),
            uses_text: Cell::default(),
            find,
            replace,
            number,
            preview,
            confirm,
        }
    }

    pub(super) fn start_bulk_rename(self: &Rc<Self>, pending: VecDeque<(FileEntry, String)>) {
        let total = pending.len();
        self.browser.begin_undo_batch();
        *self.bulk_rename.borrow_mut() = Some(Run {
            pending,
            total,
            ..Run::default()
        });
        self.next_bulk_rename(0);
    }

    fn next_bulk_rename(self: &Rc<Self>, retries: u32) {
        let Some((entry, name)) = self
            .bulk_rename
            .borrow_mut()
            .as_mut()
            .and_then(|run| run.pending.front().cloned())
        else {
            self.bulk_rename.take();
            self.browser.end_undo_batch();
            return;
        };
        if let Some(run) = self.bulk_rename.borrow_mut().as_mut() {
            run.starting = true;
            run.current_name = entry.display_name.clone();
        }
        let started = self.browser.rename(entry, name);
        let Some(run) = self.bulk_rename.borrow_mut().as_mut().map(|run| {
            run.starting = false;
            run.current = started;
            started.is_some()
        }) else {
            return;
        };
        if run {
            if let Some(run) = self.bulk_rename.borrow_mut().as_mut() {
                run.pending.pop_front();
            }
        } else if retries < BUSY_RETRIES {
            let state = Rc::downgrade(self);
            glib::timeout_add_local_once(Duration::from_millis(200), move || {
                if let Some(state) = state.upgrade() {
                    state.next_bulk_rename(retries + 1);
                }
            });
        } else {
            self.stop_bulk_rename(&crate::i18n::tr("File operations are unavailable"));
        }
    }

    /// Starts the next rename once this one is done.
    pub(super) fn bulk_rename_completed(self: &Rc<Self>, request_id: OperationRequestId) {
        let ours = self.bulk_rename.borrow_mut().as_mut().is_some_and(|run| {
            let ours = run.current == Some(request_id);
            if ours {
                run.current = None;
                run.done += 1;
            }
            ours
        });
        if ours {
            let state = Rc::downgrade(self);
            glib::idle_add_local_once(move || {
                if let Some(state) = state.upgrade() {
                    state.next_bulk_rename(0);
                }
            });
        }
    }

    /// Stops the batch and reports how far it got. True when it was ours.
    pub(super) fn bulk_rename_failed(
        self: &Rc<Self>,
        request_id: Option<OperationRequestId>,
        message: &str,
    ) -> bool {
        let ours = self
            .bulk_rename
            .borrow()
            .as_ref()
            .is_some_and(|run| match request_id {
                Some(id) => run.current == Some(id),
                None => run.starting,
            });
        if ours {
            self.stop_bulk_rename(message);
        }
        ours
    }

    fn stop_bulk_rename(&self, reason: &str) {
        let Some(run) = self.bulk_rename.take() else {
            return;
        };
        self.browser.end_undo_batch();
        let message = rust_i18n::t!(
            "Renamed %{done} of %{total}. “%{name}” was not renamed: %{reason}",
            done = run.done,
            total = run.total,
            name = run.current_name,
            reason = reason
        );
        show_error_dialog(
            &self.overlay,
            &crate::i18n::tr("Unable to rename item"),
            &message,
        );
    }
}
