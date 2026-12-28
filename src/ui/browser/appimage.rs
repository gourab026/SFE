// SPDX-License-Identifier: MIT

//! Opening an AppImage: one that is in the app menu starts, any other can be installed or
//! run once. Uninstalling is in the item menu.

use std::{
    cell::Cell,
    path::{Path, PathBuf},
    rc::Rc,
};

use gtk::{gio, glib, prelude::*};

use crate::{
    i18n::{file_size, tr},
    model::{FileEntry, Location},
    services::appimage::{self, Failure, Found, Installed, Obstacle, Places},
    ui::{
        controls::{
            ModalLayout, ModalTone, focus_button, form_label, message_dialog_description,
            message_dialog_layout, stack_actions_when_constrained,
        },
        modal::{
            ModalHost, close_on_escape, dismiss_modal_layer, modal_layer, remember_modal_focus,
            show_error_dialog,
        },
        terminal,
    },
};

const INSTALL_ERROR: &str = "Unable to install the app";
const UNINSTALL_ERROR: &str = "Unable to uninstall the app";

enum Opened {
    Installed(PathBuf),
    New(Box<Candidate>),
}

struct Candidate {
    found: Found,
    /// Whether installing replaces a version that is installed now.
    replaces: bool,
}

/// What the item menu offers for a file.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct MenuRows {
    pub(super) install: bool,
    pub(super) uninstall: bool,
}

pub(super) fn menu_rows(entry: &FileEntry) -> MenuRows {
    let Some(path) = appimage_path(entry) else {
        return MenuRows::default();
    };
    let installed = Places::default().installed_at(path);
    MenuRows {
        install: installed.is_none(),
        uninstall: installed.is_some_and(|app| app.own),
    }
}

/// Whether `entry` is started from here instead of by the menu's Run.
pub(super) fn has_own_rows(entry: &FileEntry) -> bool {
    appimage_path(entry).is_some()
}

fn appimage_path(entry: &FileEntry) -> Option<&Path> {
    entry
        .location
        .native_path()
        .filter(|path| !entry.is_directory() && appimage::has_extension(path))
}

/// Takes over when `location` is an AppImage; `false` leaves it to the usual way of opening.
pub(super) async fn open(
    location: &Location,
    parent: &glib::WeakRef<gtk::Widget>,
    context: &impl IsA<gio::AppLaunchContext>,
) -> bool {
    let Some(path) = location.native_path().map(Path::to_path_buf) else {
        return false;
    };
    let opened = gio::spawn_blocking(move || {
        if !appimage::is_appimage(&path) {
            return None;
        }
        match startable_entry(&path) {
            Some(entry) => Some(Opened::Installed(entry)),
            None => candidate(&path).map(Opened::New),
        }
    });
    let Some(opened) = opened.await.ok().flatten() else {
        return false;
    };
    let Some(parent) = parent.upgrade() else {
        return true;
    };
    match opened {
        Opened::Installed(entry) => launch(&entry, &parent, context),
        Opened::New(candidate) => offer(*candidate, &parent),
    }
    true
}

/// An entry cannot start its app once the file has lost its permission to run.
fn startable_entry(path: &Path) -> Option<PathBuf> {
    let entry = Places::default().installed_at(path)?.entry;
    gio_unix::DesktopAppInfo::from_filename(&entry).map(|_| entry)
}

fn candidate(path: &Path) -> Option<Box<Candidate>> {
    let found = appimage::inspect(path)?;
    let replaces = Places::default().earlier_version(&found).is_some();
    Some(Box::new(Candidate { found, replaces }))
}

fn launch(entry: &Path, parent: &gtk::Widget, context: &impl IsA<gio::AppLaunchContext>) {
    let launched = gio_unix::DesktopAppInfo::from_filename(entry)
        .ok_or_else(|| tr("This app is no longer installed"))
        .and_then(|app| {
            app.launch(&[], Some(context))
                .map_err(|error| error.message().to_owned())
        });
    if let Err(detail) = launched {
        show_error_dialog(parent, &tr("Unable to run program"), &detail);
    }
}

/// The item menu's Install app….
pub(super) fn show_install(location: &Location, parent: &impl IsA<gtk::Widget>) {
    let Some(path) = location.native_path().map(Path::to_path_buf) else {
        return;
    };
    let parent = parent.as_ref().downgrade();
    glib::spawn_future_local(async move {
        let candidate = gio::spawn_blocking(move || candidate(&path)).await;
        let Some(parent) = parent.upgrade() else {
            return;
        };
        match candidate.ok().flatten() {
            Some(candidate) => offer(*candidate, &parent),
            None => show_error_dialog(&parent, &tr(INSTALL_ERROR), &tr("This is not an AppImage.")),
        }
    });
}

fn offer(candidate: Candidate, parent: &gtk::Widget) {
    match obstacle_text(candidate.found.obstacle) {
        Some(text) => show_error_dialog(parent, &tr("This app can't run on this computer"), &text),
        None => show_install_dialog(candidate, parent),
    }
}

fn obstacle_text(obstacle: Option<Obstacle>) -> Option<String> {
    Some(match obstacle? {
        Obstacle::Processor(processor) => rust_i18n::t!(
            "It was made for another type of processor: %{processor}.",
            processor = processor
        )
        .into_owned(),
        Obstacle::Libfuse2 => tr(
            "It needs libfuse2. Install the package called libfuse2, fuse2 or fuse-libs, then open the app again.",
        ),
    })
}

fn failure_text(failure: &Failure, forbidden: &str) -> String {
    match failure {
        Failure::ProgramsForbidden => tr(forbidden),
        Failure::Io(error) => crate::services::io_error_message(error),
    }
}

/// An open dialog that stays while its work is under way.
#[derive(Clone)]
struct Dialog {
    layout: Rc<ModalLayout>,
    layer: gtk::Box,
    host: Rc<ModalHost>,
    busy: Rc<Cell<bool>>,
}

impl Dialog {
    fn show(layout: ModalLayout, parent: &gtk::Widget) -> Option<Self> {
        let host = ModalHost::blurred_for(parent)?;
        stack_actions_when_constrained(&layout);
        let busy = Rc::new(Cell::new(false));
        let blocked = busy.clone();
        let layer = modal_layer(
            &layout.content,
            &host.overlay,
            host.blurred_root.clone(),
            Some(Rc::new(move || blocked.get())),
        );
        remember_modal_focus(&layer, &host.overlay);
        host.overlay.add_overlay(&layer);
        let dialog = Self {
            layout: Rc::new(layout),
            layer,
            host: Rc::new(host),
            busy,
        };
        for button in [&dialog.layout.cancel, &dialog.layout.close] {
            let dialog = dialog.clone();
            button.connect_clicked(move |_| dialog.cancel());
        }
        let escaped = dialog.clone();
        close_on_escape(&dialog.layer, move || escaped.cancel());
        Some(dialog)
    }

    fn cancel(&self) {
        if !self.busy.get() {
            self.dismiss();
        }
    }

    fn dismiss(&self) {
        dismiss_modal_layer(
            &self.layer,
            &self.host.overlay,
            self.host.blurred_root.as_ref(),
        );
    }

    fn start_work(&self) {
        self.busy.set(true);
        self.layout.set_loading(true, None);
        self.layout.actions.set_sensitive(false);
        self.layout.close.set_sensitive(false);
    }
}

fn show_install_dialog(candidate: Candidate, parent: &gtk::Widget) {
    let found = Rc::new(candidate.found);
    let layout = message_dialog_layout(
        crate::assets::icons::PACKAGE_PLUS,
        &rust_i18n::t!("Install “%{name}”?", name = found.details.name),
        &found.path.file_name().unwrap_or_default().to_string_lossy(),
        &tr("Install"),
        ModalTone::Accent,
    );
    layout.body.append(&message_dialog_description(&tr(
        "It moves to your Applications folder and appears in the app menu.",
    )));
    if candidate.replaces {
        layout.body.append(&message_dialog_description(&tr(
            "This replaces the installed version, which goes to the Trash.",
        )));
    }
    layout.body.append(&facts(&found));
    layout.body.append(&message_dialog_description(&tr(
        "Apps run with all your permissions. Only use apps you trust.",
    )));
    let run = gtk::Button::with_label(&tr("Run once"));
    run.add_css_class("action-dialog-cancel");
    layout
        .actions
        .insert_child_after(&run, Some(&layout.cancel));
    let Some(dialog) = Dialog::show(layout, parent) else {
        return;
    };
    focus_button(&dialog.layout.confirm);

    let (running, app, error_parent) = (dialog.clone(), found.clone(), parent.clone());
    run.connect_clicked(move |_| {
        running.dismiss();
        run_once(&app, &error_parent);
    });
    let (installing, parent) = (dialog.clone(), parent.clone());
    dialog
        .layout
        .confirm
        .connect_clicked(move |_| install(&installing, &found, &parent));
}

fn facts(found: &Found) -> gtk::Grid {
    let grid = gtk::Grid::builder()
        .row_spacing(4)
        .column_spacing(16)
        .build();
    let version = found.details.version.clone();
    let rows = [
        ("Version", version),
        ("Size", Some(file_size(found.size))),
        (
            "Destination",
            Some(super::paths::compact_display_path(&Location::local(
                Places::default().apps,
            ))),
        ),
    ];
    let shown = rows
        .into_iter()
        .filter_map(|(name, value)| Some((name, value?)));
    for (row, (name, value)) in (0..).zip(shown) {
        let value = gtk::Label::new(Some(&value));
        value.set_xalign(0.0);
        value.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        grid.attach(&form_label(&tr(name)), 0, row, 1, 1);
        grid.attach(&value, 1, row, 1, 1);
    }
    grid
}

fn install(dialog: &Dialog, found: &Rc<Found>, parent: &gtk::Widget) {
    dialog.start_work();
    let (dialog, found, parent) = (dialog.clone(), Found::clone(found), parent.clone());
    glib::spawn_future_local(async move {
        let installed = gio::spawn_blocking(move || Places::default().install(&found)).await;
        dialog.dismiss();
        match installed {
            Ok(Ok(app)) => show_installed(&dialog.host.overlay, &app),
            Ok(Err(failure)) => {
                tracing::warn!(?failure, "unable to install an AppImage");
                let forbidden = "Programs can't run on the drive with your Applications folder.";
                show_error_dialog(
                    &parent,
                    &tr(INSTALL_ERROR),
                    &failure_text(&failure, forbidden),
                );
            }
            Err(_) => show_unexpected_error(&parent, INSTALL_ERROR),
        }
    });
}

fn show_unexpected_error(parent: &gtk::Widget, title: &str) {
    let detail = tr(crate::services::UNEXPECTED_SYSTEM_ERROR);
    show_error_dialog(parent, &tr(title), &detail);
}

fn show_installed(overlay: &gtk::Overlay, app: &Installed) {
    let text = rust_i18n::t!("“%{name}” is in your app menu.", name = app.name);
    let (entry, weak) = (app.entry.clone(), overlay.downgrade());
    crate::ui::notice::show_offer(overlay, &text, &tr("Open"), move || {
        if let Some(overlay) = weak.upgrade() {
            let context = crate::ui::launch_context::for_display(&overlay.display());
            launch(&entry, overlay.upcast_ref(), &context);
        }
    });
}

fn run_once(found: &Found, parent: &gtk::Widget) {
    let found = found.clone();
    let launched = terminal::spawn_reaped(move || {
        found.prepare().map_err(|failure| {
            failure_text(
                &failure,
                "Programs can't run on this drive. Install the app to use it.",
            )
        })?;
        let command = if found.needs_terminal() {
            terminal::Terminal::resolve()
                .ok_or_else(terminal::no_terminal_message)?
                .exec_command(&found.words())
        } else {
            found.command()
        };
        crate::host::detached(command)
            .spawn()
            .map_err(|error| crate::services::io_error_message(&error))
    });
    let parent = parent.downgrade();
    glib::spawn_future_local(async move {
        if let (Err(detail), Some(parent)) = (launched.await, parent.upgrade()) {
            show_error_dialog(&parent, &tr("Unable to run program"), &detail);
        }
    });
}

/// The item menu's Uninstall app….
pub(super) fn show_uninstall(location: &Location, parent: &impl IsA<gtk::Widget>) {
    let Some(app) = location
        .native_path()
        .and_then(|path| Places::default().own_at(path))
    else {
        return;
    };
    let layout = message_dialog_layout(
        crate::assets::icons::TRASH,
        &rust_i18n::t!("Uninstall “%{name}”?", name = app.name),
        &location.display_name(),
        &tr("Uninstall"),
        ModalTone::Danger,
    );
    layout.body.append(&message_dialog_description(&tr(
        "It goes to the Trash and leaves the app menu. The app's own settings and files stay.",
    )));
    let parent = parent.as_ref().clone();
    let Some(dialog) = Dialog::show(layout, &parent) else {
        return;
    };
    focus_button(&dialog.layout.cancel);
    let removing = dialog.clone();
    dialog
        .layout
        .confirm
        .connect_clicked(move |_| uninstall(&removing, app.clone(), &parent));
}

fn uninstall(dialog: &Dialog, app: Installed, parent: &gtk::Widget) {
    dialog.start_work();
    let (dialog, parent) = (dialog.clone(), parent.clone());
    glib::spawn_future_local(async move {
        let removed = gio::spawn_blocking(move || Places::default().uninstall(&app)).await;
        dialog.dismiss();
        match removed {
            Ok(Ok(())) => {}
            Ok(Err(error)) => {
                let detail = crate::services::io_error_message(&error);
                show_error_dialog(&parent, &tr(UNINSTALL_ERROR), &detail);
            }
            Err(_) => show_unexpected_error(&parent, UNINSTALL_ERROR),
        }
    });
}

#[cfg(test)]
mod tests;
