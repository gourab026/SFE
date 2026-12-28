// SPDX-License-Identifier: MIT

//! Check File Types: files whose ending does not fit their content, and the question
//! before a program that looks like a document is opened.

use std::{
    cell::RefCell,
    collections::VecDeque,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

use gtk::{gio, glib, prelude::*};

use super::ViewState;
use crate::{
    i18n::tr,
    model::{FileEntry, Location},
    services::file_kind::{self, Disguise, Mismatch, Report},
    ui::{
        controls::{
            ModalTone, focus_button, form_check_button, message_dialog_description,
            message_dialog_layout, modal_layout_with_tone,
        },
        modal::{
            ModalHost, close_on_escape, dismiss_modal_layer, focus_modal_layer, modal_layer,
            remember_modal_focus, show_error_dialog,
        },
        paged::PagedList,
    },
};

const ROWS: usize = 8;
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

struct Check {
    root: PathBuf,
    status: gtk::Label,
    list: Rc<PagedList>,
    rename: gtk::Button,
    chosen: RefCell<Vec<(Mismatch, gtk::CheckButton)>>,
    cancel: Arc<AtomicBool>,
}

impl Check {
    fn new(root: PathBuf, body: &gtk::Box, rename: gtk::Button) -> Rc<Self> {
        let status = line("duplicates-status");
        status.set_text(&tr("Looking for files…"));
        let list = PagedList::new(ROWS, 6);
        body.add_css_class("duplicates-body");
        body.append(&status);
        list.append_to(body);
        rename.set_sensitive(false);
        Rc::new(Self {
            root,
            status,
            list,
            rename,
            chosen: RefCell::default(),
            cancel: Arc::default(),
        })
    }

    fn start(self: &Rc<Self>) {
        let checked = Arc::new(AtomicUsize::new(0));
        let weak = Rc::downgrade(self);
        let shown = checked.clone();
        let progress = glib::timeout_add_local(PROGRESS_INTERVAL, move || {
            let Some(check) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let files = shown.load(Ordering::Relaxed);
            if files > 0 {
                check
                    .status
                    .set_text(&crate::i18n::count("files_found", files));
            }
            glib::ControlFlow::Continue
        });
        let (root, cancel) = (self.root.clone(), self.cancel.clone());
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let report = gio::spawn_blocking(move || {
                file_kind::scan(&root, &cancel, &mut |files| {
                    checked.store(files, Ordering::Relaxed);
                })
            })
            .await;
            progress.remove();
            if let (Some(check), Ok(Some(report))) = (weak.upgrade(), report) {
                check.show(report);
            }
        });
    }

    fn show(self: &Rc<Self>, report: Report) {
        self.status.set_text(&summary(&report));
        let mut chosen = Vec::new();
        let mut rows: Vec<gtk::Widget> = report
            .disguised
            .iter()
            .map(|(path, disguise)| self.disguised_row(path, *disguise).upcast())
            .collect();
        for found in report.found {
            let (row, check) = self.row(&found);
            let weak = Rc::downgrade(self);
            check.connect_toggled(move |_| {
                if let Some(view) = weak.upgrade() {
                    view.update_rename();
                }
            });
            rows.push(row.upcast());
            chosen.push((found, check));
        }
        self.chosen.replace(chosen);
        self.list.show(&rows);
        self.update_rename();
    }

    fn row(&self, found: &Mismatch) -> (gtk::Box, gtk::CheckButton) {
        let name = found.path.file_name().unwrap_or_default().to_string_lossy();
        let check = form_check_button(&rust_i18n::t!(
            "%{old} to %{new}",
            old = name,
            new = found.fitting_name
        ));
        check.set_active(!found.taken);
        check.set_sensitive(!found.taken);
        let mut detail = vec![gio::content_type_get_description(found.kind.content_type).into()];
        if let Some(folder) = self.folder_of(&found.path) {
            detail.push(folder);
        }
        if found.taken {
            detail.push(tr("Name already taken"));
        }
        let note = line("duplicates-note");
        note.set_text(&detail.join(" · "));
        note.add_css_class("file-type-detail");
        let row = gtk::Box::new(gtk::Orientation::Vertical, 0);
        row.append(&check);
        row.append(&note);
        (row, check)
    }

    fn disguised_row(&self, path: &Path, disguise: Disguise) -> gtk::Box {
        let name = line("duplicates-status");
        let shown = path.strip_prefix(&self.root).unwrap_or(path);
        name.set_text(&file_kind::without_hidden_marks(&shown.to_string_lossy()));
        let note = line("duplicates-note");
        note.set_ellipsize(gtk::pango::EllipsizeMode::None);
        note.set_wrap(true);
        note.set_text(&warning(disguise, &ending_of(path)));
        let row = gtk::Box::new(gtk::Orientation::Vertical, 0);
        row.append(&name);
        row.append(&note);
        row
    }

    fn folder_of(&self, path: &Path) -> Option<String> {
        let folder = path.parent()?.strip_prefix(&self.root).ok()?;
        (!folder.as_os_str().is_empty()).then(|| folder.display().to_string())
    }

    fn update_rename(&self) {
        let any = self
            .chosen
            .borrow()
            .iter()
            .any(|(_, check)| check.is_active());
        self.rename.set_sensitive(any);
    }

    fn chosen(&self) -> Vec<Mismatch> {
        self.chosen
            .borrow()
            .iter()
            .filter(|(_, check)| check.is_active())
            .map(|(found, _)| found.clone())
            .collect()
    }
}

fn line(class: &str) -> gtk::Label {
    let label = gtk::Label::builder()
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::Middle)
        .build();
    label.add_css_class(class);
    label
}

fn summary(report: &Report) -> String {
    let mut parts = Vec::new();
    if !report.disguised.is_empty() {
        let programs = report.disguised.len();
        parts.push(crate::i18n::count("disguised_programs", programs));
    }
    if !report.found.is_empty() {
        parts.push(crate::i18n::count("unfitting_endings", report.found.len()));
    }
    if parts.is_empty() {
        parts.push(tr("Every ending fits its file."));
    }
    if report.truncated {
        parts.push(tr("Only the first 500 files are shown."));
    }
    if report.unreadable > 0 {
        parts.push(crate::i18n::count("unreadable", report.unreadable));
    }
    parts.join(" ")
}

impl ViewState {
    pub(super) fn show_file_types(self: &Rc<Self>, root: PathBuf) {
        let title = tr("Check File Types");
        if crate::adapters::mount_watch::latest().is_remote_share(&root) {
            show_error_dialog(
                &self.overlay,
                &title,
                &tr("File types can only be checked on this computer's drives."),
            );
            return;
        }
        let Some(ModalHost {
            overlay,
            blurred_root,
        }) = ModalHost::blurred_for(&self.overlay)
        else {
            return;
        };
        let layout = modal_layout_with_tone(
            crate::assets::icons::FILE_TYPE,
            &title,
            &super::paths::compact_display_path(&Location::local(root.clone())),
            &tr("Rename"),
            ModalTone::Accent,
        );
        layout.content.add_css_class("duplicates-dialog");
        layout
            .subtitle
            .set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        let check = Check::new(root, &layout.body, layout.confirm.clone());
        let layer = modal_layer(&layout.content, &overlay, blurred_root.clone(), None);
        remember_modal_focus(&layer, &overlay);
        overlay.add_overlay(&layer);
        let close: Rc<dyn Fn()> = {
            let (layer, check) = (layer.clone(), check.clone());
            Rc::new(move || {
                check.cancel.store(true, Ordering::Relaxed);
                dismiss_modal_layer(&layer, &overlay, blurred_root.as_ref());
            })
        };
        for button in [&layout.close, &layout.cancel] {
            let close = close.clone();
            button.connect_clicked(move |_| close());
        }
        let escaped = close.clone();
        close_on_escape(&layer, move || escaped());
        let weak = Rc::downgrade(self);
        let confirmed = check.clone();
        layout.confirm.connect_clicked(move |_| {
            let chosen = confirmed.chosen();
            close();
            if let Some(state) = weak.upgrade() {
                state.fix_endings(chosen);
            }
        });
        focus_modal_layer(&layer);
        check.start();
    }

    fn fix_endings(self: &Rc<Self>, chosen: Vec<Mismatch>) {
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let mut renames: VecDeque<(FileEntry, String)> = VecDeque::new();
            for found in chosen {
                let location = Location::local(found.path);
                if let Ok(entry) = crate::adapters::query_file_entry(location).await {
                    renames.push_back((entry, found.fitting_name));
                }
            }
            if let Some(state) = weak.upgrade()
                && !renames.is_empty()
            {
                state.start_bulk_rename(renames);
            }
        });
    }
}

/// The type of a file whose ending says something else.
pub(super) async fn real_type(location: &Location) -> Option<String> {
    let path = location.native_path()?.to_path_buf();
    let name = path.file_name()?.to_str()?.to_owned();
    let ending = Path::new(&name).extension()?.to_str()?.to_owned();
    let read = gio::spawn_blocking(move || file_kind::kind_of(&path));
    let kind = read.await.ok()?.ok()??;
    file_kind::mismatch(&name, kind)?;
    Some(
        rust_i18n::t!(
            "%{kind} (named .%{ending})",
            kind = gio::content_type_get_description(kind.content_type),
            ending = ending
        )
        .into_owned(),
    )
}

/// Whether to go on opening `location`; asks first when it is a program in disguise.
pub(super) async fn may_open(location: &Location, parent: &glib::WeakRef<gtk::Widget>) -> bool {
    let Some(path) = location.native_path().map(Path::to_path_buf) else {
        return true;
    };
    let ending = ending_of(&path);
    let disguise = gio::spawn_blocking(move || file_kind::disguise_of(&path)).await;
    let Some(disguise) = disguise.ok().flatten() else {
        return true;
    };
    let Some(parent) = parent.upgrade() else {
        return false;
    };
    ask(
        &parent,
        &location.display_name(),
        &warning(disguise, &ending),
    )
    .await
}

fn ending_of(path: &Path) -> String {
    path.extension()
        .map(|ending| ending.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn warning(disguise: Disguise, ending: &str) -> String {
    match disguise {
        Disguise::TurnedName => rust_i18n::t!(
            "Hidden characters turn part of this name around. It really ends in .%{ending} and can start a program.",
            ending = ending
        )
        .into_owned(),
        Disguise::DoubleEnding => rust_i18n::t!(
            "It is named like a document, but it ends in .%{ending} and can start a program.",
            ending = ending
        )
        .into_owned(),
        Disguise::ProgramInside => {
            tr("It is named like a document, but there is a program inside.")
        }
    }
}

async fn ask(parent: &gtk::Widget, name: &str, text: &str) -> bool {
    let Some(ModalHost {
        overlay,
        blurred_root,
    }) = ModalHost::blurred_for(parent)
    else {
        return false;
    };
    let layout = message_dialog_layout(
        crate::assets::icons::SCAN_ATTENTION,
        &tr("This is not a document"),
        &file_kind::without_hidden_marks(name),
        &tr("Open anyway"),
        ModalTone::Danger,
    );
    layout.body.append(&message_dialog_description(text));
    let layer = modal_layer(&layout.content, &overlay, blurred_root.clone(), None);
    remember_modal_focus(&layer, &overlay);
    overlay.add_overlay(&layer);
    let (sender, answer) = futures_channel::oneshot::channel();
    let sender = RefCell::new(Some(sender));
    let finish: Rc<dyn Fn(bool)> = {
        let layer = layer.clone();
        Rc::new(move |open| {
            if let Some(sender) = sender.borrow_mut().take() {
                dismiss_modal_layer(&layer, &overlay, blurred_root.as_ref());
                let _ = sender.send(open);
            }
        })
    };
    for (button, open) in [
        (&layout.close, false),
        (&layout.cancel, false),
        (&layout.confirm, true),
    ] {
        let finish = finish.clone();
        button.connect_clicked(move |_| finish(open));
    }
    close_on_escape(&layer, move || finish(false));
    focus_button(&layout.cancel);
    answer.await.unwrap_or(false)
}
