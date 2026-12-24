// SPDX-License-Identifier: MIT

//! Recover deleted files: the dialog of a drive's menu, then a card while PhotoRec searches.

use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use gtk::{gio, glib, prelude::*};

use super::{ModalShell, drive_ops, field_block, modal_shell, wire_modal_close_except_confirm};
use crate::{
    assets,
    services::{
        package_manager::PackageManager,
        recovery::{
            self, Ending, Kinds, Progress, Recovery, RecoveryError, Request, Scan, Status, Tools,
        },
    },
    ui::{
        missing_tools::{MissingTool, show_missing_tools},
        modal::{ModalHost, dismiss_modal_layer, show_error_dialog},
        progress_dock::CompactProgress,
        settings::abbreviate_home,
    },
};

const POLL_INTERVAL: Duration = Duration::from_secs(1);
const NOTE_WIDTH_CHARS: i32 = 56;

/// A local drive Recover deleted files can search.
#[derive(Clone)]
pub(in crate::ui::window) struct Drive {
    name: String,
    device: PathBuf,
    mounted_at: Option<PathBuf>,
}

impl Drive {
    pub(in crate::ui::window) fn of(volume: &gio::Volume) -> Option<Self> {
        let device = drive_ops::block_device_for_volume(volume)
            .filter(|device| recovery::may_recover_from(device))?;
        Some(Self {
            name: volume.name().to_string(),
            device,
            mounted_at: volume.get_mount().and_then(|mount| mount.root().path()),
        })
    }
}

fn kinds_label(kinds: Kinds) -> &'static str {
    match kinds {
        Kinds::Media => "Photos, videos and music",
        Kinds::Documents => "Documents",
        Kinds::Everything => "All files",
    }
}

fn scan_label(scan: Scan) -> &'static str {
    match scan {
        Scan::Deleted => "Deleted files only (faster)",
        Scan::WholeDrive => "The whole drive (if it was formatted or is damaged)",
    }
}

struct Form {
    kinds: gtk::DropDown,
    scan: gtk::DropDown,
    folder: gtk::Button,
    problem: gtk::Label,
    save_in: RefCell<Option<PathBuf>>,
    starting: Cell<bool>,
}

pub(in crate::ui::window) fn show_recover_dialog(parent: &gtk::Widget, drive: Drive) {
    let Drive {
        name,
        device,
        mounted_at,
    } = drive;
    let Some(shell) = modal_shell(
        parent,
        assets::icons::HARD_DRIVE,
        &crate::i18n::tr("Recover deleted files"),
        &format!("{name} ({})", device.display()),
        &crate::i18n::tr("Start search"),
        false,
    ) else {
        return;
    };
    shell.layout.content.set_width_request(560);
    shell.layout.confirm.set_sensitive(false);
    let form = build_form(&shell);
    wire_modal_close_except_confirm(&shell);
    shell.layout.cancel.grab_focus();
    let shell = Rc::new(shell);
    let confirm = shell.layout.confirm.clone();
    let weak = Rc::downgrade(&shell);
    confirm.connect_clicked(move |_| {
        let (Some(shell), Some(save_in)) = (weak.upgrade(), form.save_in.borrow().clone()) else {
            return;
        };
        if form.starting.replace(true) {
            return;
        }
        let request = Request {
            device: device.clone(),
            mounted_at: mounted_at.clone(),
            save_in,
            folder_name: crate::i18n::tr("Recovered files"),
            kinds: Kinds::ALL[form.kinds.selected() as usize % Kinds::ALL.len()],
            scan: Scan::ALL[form.scan.selected() as usize % Scan::ALL.len()],
        };
        shell.layout.confirm.set_sensitive(false);
        glib::MainContext::default().spawn_local(start(shell, form.clone(), name.clone(), request));
    });
    keep_until_closed(shell);
}

/// The confirm handler holds the shell weakly, so the dialog's own layer keeps it.
fn keep_until_closed(shell: Rc<ModalShell>) {
    let held = RefCell::new(Some(shell.clone()));
    shell.layer.connect_unrealize(move |_| {
        held.take();
    });
}

fn build_form(shell: &ModalShell) -> Rc<Form> {
    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    body.append(&note(
        "Save nothing new on this drive until you are done: new files can overwrite deleted ones. The drive is only read, never changed.",
    ));
    let kinds = choice("Look for", Kinds::ALL.map(kinds_label));
    body.append(&field_block("Look for", &kinds));
    let scan = choice("Search", Scan::ALL.map(scan_label));
    body.append(&field_block("Search", &scan));
    let folder = gtk::Button::with_label(&crate::i18n::tr("Choose a folder on another drive…"));
    folder.add_css_class("settings-action-button");
    if let Some(label) = folder.child().and_downcast::<gtk::Label>() {
        label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    }
    body.append(&field_block("Save to", &folder));
    body.append(&note(
        "Recovered files lose their old names, and some may be incomplete. You are asked for an administrator password to read the drive.",
    ));
    let problem = note("");
    problem.add_css_class("form-message");
    problem.add_css_class("error");
    problem.set_visible(false);
    body.append(&problem);
    shell.layout.body.append(&body);
    let form = Rc::new(Form {
        kinds,
        scan,
        folder,
        problem,
        save_in: RefCell::new(None),
        starting: Cell::new(false),
    });
    let weak = Rc::downgrade(&form);
    let confirm = shell.layout.confirm.downgrade();
    form.folder.connect_clicked(move |button| {
        let weak = weak.clone();
        let confirm = confirm.clone();
        choose_folder(button, move |path| {
            let (Some(form), Some(confirm)) = (weak.upgrade(), confirm.upgrade()) else {
                return;
            };
            form.folder.set_label(&abbreviate_home(&path));
            form.save_in.replace(Some(path));
            form.problem.set_visible(false);
            confirm.set_sensitive(!form.starting.get());
        });
    });
    form
}

fn note(text: &str) -> gtk::Label {
    let label = gtk::Label::builder()
        .label(crate::i18n::tr(text))
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .max_width_chars(NOTE_WIDTH_CHARS)
        .build();
    label.add_css_class("dim-label");
    label
}

fn choice<const COUNT: usize>(label: &str, choices: [&str; COUNT]) -> gtk::DropDown {
    let choices = choices.map(crate::i18n::tr);
    let selector = gtk::DropDown::from_strings(&choices.each_ref().map(String::as_str));
    selector.add_css_class("form-control");
    crate::ui::accessibility::set_label(&selector, &crate::i18n::tr(label));
    selector
}

fn choose_folder(button: &gtk::Button, chosen: impl Fn(PathBuf) + 'static) {
    let window = button.root().and_downcast::<gtk::Window>();
    let dialog = gtk::FileDialog::builder()
        .title(crate::i18n::tr("Choose where to save recovered files"))
        .modal(true)
        .build();
    dialog.select_folder(window.as_ref(), gio::Cancellable::NONE, move |result| {
        if let Some(path) = result.ok().and_then(|file| file.path()) {
            chosen(path);
        }
    });
}

async fn start(shell: Rc<ModalShell>, form: Rc<Form>, name: String, request: Request) {
    let started = gio::spawn_blocking(move || {
        let tools = Tools::find().ok_or(RecoveryError::MissingTools);
        tools
            .and_then(|tools| Recovery::start(&request, &tools))
            .map_err(|error| (error, PackageManager::detect()))
    })
    .await;
    let Ok(started) = started else {
        return;
    };
    let close = || dismiss_modal_layer(&shell.layer, &shell.overlay, shell.blurred_root.as_ref());
    match started {
        Ok(recovery)
            if shell.layer.parent().is_some() && !shell.layer.has_css_class("dismissing") =>
        {
            close();
            RecoveryCard::show(&shell.overlay, &name, recovery);
        }
        // Closed while it started; dropping it stops the search.
        Ok(_) => {}
        Err((RecoveryError::MissingTools, manager)) => {
            show_photorec_missing(&shell.overlay, manager);
            close();
        }
        Err((error, _)) => {
            form.starting.set(false);
            form.problem.set_text(&error_text(&error));
            form.problem.set_visible(true);
            shell.layout.confirm.set_sensitive(true);
        }
    }
}

fn show_photorec_missing(overlay: &gtk::Overlay, manager: Option<PackageManager>) {
    use PackageManager::{Apt, Dnf, Pacman, Zypper};
    show_missing_tools(
        overlay,
        &crate::i18n::tr("Recovering deleted files uses PhotoRec, a free recovery program."),
        &[MissingTool {
            name: "PhotoRec",
            packages: &[
                (Pacman, "testdisk"),
                (Apt, "testdisk"),
                (Dnf, "testdisk"),
                (Zypper, "photorec"),
            ],
        }],
        manager,
    );
}

fn error_text(error: &RecoveryError) -> String {
    crate::i18n::tr(match error {
        RecoveryError::MissingTools => {
            "Recovering deleted files uses PhotoRec, a free recovery program."
        }
        RecoveryError::NotADrive => "This drive cannot be searched.",
        RecoveryError::SameDrive => {
            "Choose a folder on another drive. Saving here could overwrite the files you want back."
        }
        RecoveryError::NetworkFolder => {
            "Choose a folder on this computer or a connected drive, not a network folder."
        }
        RecoveryError::NoSpace => "That folder's drive needs more than 2 GB of free space.",
        RecoveryError::NotAuthorized | RecoveryError::Dismissed => {
            "Searching the drive needs an administrator's permission."
        }
        RecoveryError::Failed(detail) => return detail.clone(),
    })
}

struct RecoveryCard {
    card: CompactProgress,
    overlay: gtk::Overlay,
    recovery: Arc<Recovery>,
}

impl RecoveryCard {
    fn show(overlay: &gtk::Overlay, name: &str, recovery: Recovery) {
        let recovery = Arc::new(recovery);
        let overlay = ModalHost::for_widget(overlay).map_or(overlay.clone(), |host| host.overlay);
        let card = CompactProgress::new(&overlay, assets::icons::HARD_DRIVE);
        card.title.set_text(&crate::i18n::tr("Recovering files"));
        card.info.set_text(name);
        card.destination
            .set_text(&format!("→ {}", abbreviate_home(recovery.folder())));
        card.status.set_visible(false);
        let stopped = recovery.clone();
        card.set_cancel_action(Rc::new(move || stopped.stop()));
        // The search must not outlive the window that shows it.
        if let Some(window) = overlay.root().and_downcast::<gtk::Window>() {
            let weak = Arc::downgrade(&recovery);
            window.connect_unrealize(move |_| {
                if let Some(recovery) = weak.upgrade() {
                    recovery.stop();
                }
            });
        }
        let state = Self {
            card,
            overlay,
            recovery,
        };
        glib::MainContext::default().spawn_local(state.follow());
    }

    async fn follow(self) {
        loop {
            let recovery = self.recovery.clone();
            let Ok(status) = gio::spawn_blocking(move || recovery.poll()).await else {
                self.card.remove();
                return;
            };
            match status {
                Status::Asking => {
                    self.card
                        .meta
                        .set_text(&crate::i18n::tr("Waiting for an administrator password…"));
                    crate::ui::block_bar::pulse(&self.card.progress);
                }
                Status::Running(progress) => self.show_progress(progress),
                Status::Done(ending, files) => return self.finish(ending, files),
                Status::Failed(error) => return self.fail(&error),
            }
            glib::timeout_future(POLL_INTERVAL).await;
        }
    }

    fn show_progress(&self, progress: Progress) {
        self.card.meta.set_text(&progress_text(progress));
        crate::ui::block_bar::pulse(&self.card.progress);
    }

    fn finish(self, ending: Ending, files: usize) {
        if ending == Ending::Stopped && files == 0 {
            self.card.remove();
            return;
        }
        self.card.info.set_text(&ending_text(ending, files));
        if files == 0 {
            self.card.destination.set_visible(false);
        }
        // A search can take hours, so its result stays until it is dismissed.
        self.card.pin.set_active(true);
        self.card.completed(&crate::i18n::tr(if files == 0 {
            "No files recovered"
        } else {
            "Files recovered"
        }));
    }

    fn fail(self, error: &RecoveryError) {
        self.card.remove();
        if *error != RecoveryError::Dismissed && self.overlay.root().is_some() {
            show_error_dialog(
                &self.overlay,
                &crate::i18n::tr("Could not search the drive"),
                &error_text(error),
            );
        }
    }
}

fn progress_text(progress: Progress) -> String {
    let files = rust_i18n::t!(
        "%{files} found",
        files = crate::i18n::count("files", progress.files)
    );
    if progress.read == 0 || progress.size == 0 {
        return files.into_owned();
    }
    let read = rust_i18n::t!(
        "%{read} of %{size} read",
        read = crate::i18n::file_size(progress.read.min(progress.size)),
        size = crate::i18n::file_size(progress.size)
    );
    format!("{files} · {read}")
}

fn ending_text(ending: Ending, files: usize) -> String {
    let found = rust_i18n::t!("%{files} found", files = crate::i18n::count("files", files));
    let reason = match ending {
        Ending::Finished => return found.into_owned(),
        Ending::Stopped => "The search was stopped early.",
        Ending::Full => "The search stopped because the drive it saves to is almost full.",
        Ending::Stalled => "The search stopped because the drive no longer answered.",
    };
    format!("{found}. {}", crate::i18n::tr(reason))
}

#[cfg(test)]
mod tests;
