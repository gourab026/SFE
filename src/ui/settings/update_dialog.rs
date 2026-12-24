// SPDX-License-Identifier: MIT

//! The dialog that offers a release and installs it.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gtk::prelude::*;

use super::{
    super::{
        blur::BlurBin,
        browser::dismiss_modal_layer,
        controls::{ModalLayout, modal_layout},
        modal::{close_on_escape, modal_layer_with_backdrop},
    },
    install::{
        FINALIZING_STATUS, InstallCallbacks, InstallGuard, InstallLauncher, InstallProgress,
        default_install_launcher, offer_label, open_download_page, start_install, updates_by_hand,
    },
    release_notes::{set_release_note_blocks, set_release_notes_message},
    restart::{restart, restart_application},
};
use crate::{
    assets::icons,
    services::{InstallCancel, InstallRequest, ReleaseMetadata},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UpdateDialogPhase {
    Ready,
    Downloading,
    Finalizing,
    Cancelled,
    Failed,
    Installed,
}

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "tests drive the dialog through these handles")
)]
pub(super) struct UpdateDialog {
    pub(super) layer: gtk::Box,
    pub(super) cancel: gtk::Button,
    pub(super) close: gtk::Button,
    pub(super) action: gtk::Button,
    pub(super) status: gtk::Label,
    pub(super) escape: gtk::EventControllerKey,
}

pub(crate) fn show_update_dialog(
    parent: &gtk::Window,
    release: &ReleaseMetadata,
    install: InstallRequest,
    install_guard: InstallGuard,
) {
    let _dialog = build_update_dialog(
        parent,
        release,
        install,
        install_guard,
        default_install_launcher(),
    );
}

/// Where the dialog is shown: the window's overlay and the root it blurs.
#[derive(Clone)]
struct DialogHost {
    overlay: gtk::Overlay,
    root: Option<BlurBin>,
}

impl DialogHost {
    fn dismiss(&self, layer: &gtk::Box) {
        dismiss_modal_layer(layer, &self.overlay, self.root.as_ref());
    }
}

/// The dialog widgets an install updates as it progresses.
#[derive(Clone)]
struct DialogView {
    status: gtk::Label,
    progress: gtk::ProgressBar,
    action: gtk::Button,
    cancel: gtk::Button,
    close: gtk::Button,
}

impl DialogView {
    fn set_dismissible(&self, enabled: bool) {
        self.cancel.set_sensitive(enabled);
        self.close.set_sensitive(enabled);
    }
}

/// The dialog's phase and the handles that can change it.
#[derive(Clone)]
struct DialogCore {
    view: DialogView,
    host: DialogHost,
    phase: Rc<Cell<UpdateDialogPhase>>,
    cancel_handle: Rc<RefCell<Option<InstallCancel>>>,
}

impl DialogCore {
    fn enter_finalizing(&self) {
        self.phase.set(UpdateDialogPhase::Finalizing);
        self.view.progress.set_fraction(1.0);
        self.view
            .status
            .set_text(&crate::i18n::tr(FINALIZING_STATUS));
        self.view.set_dismissible(false);
    }

    fn close_dialog(&self, layer: &gtk::Box) {
        match self.phase.get() {
            UpdateDialogPhase::Finalizing => return,
            UpdateDialogPhase::Downloading => {
                let committed = self
                    .cancel_handle
                    .borrow()
                    .as_ref()
                    .is_some_and(|handle| !handle.cancel());
                if committed {
                    // The installer can commit before its Finalizing event reaches the UI.
                    self.enter_finalizing();
                    return;
                }
                self.cancel_handle.take();
                self.phase.set(UpdateDialogPhase::Cancelled);
            }
            UpdateDialogPhase::Ready
            | UpdateDialogPhase::Cancelled
            | UpdateDialogPhase::Failed
            | UpdateDialogPhase::Installed => {}
        }
        self.host.dismiss(layer);
    }
}

/// What it takes to install the offered release.
#[derive(Clone)]
struct DialogOffer {
    install: InstallRequest,
    install_guard: InstallGuard,
    launcher: InstallLauncher,
    /// Set where the user replaces SFE by hand.
    download_page: Option<String>,
}

/// The action button's flow, from the offer through the install to restart.
#[derive(Clone)]
struct DialogFlow {
    core: DialogCore,
    layer: gtk::Box,
    offer: DialogOffer,
    application: Option<gtk::Application>,
}

pub(super) fn build_update_dialog(
    parent: &gtk::Window,
    release: &ReleaseMetadata,
    install: InstallRequest,
    install_guard: InstallGuard,
    launcher: InstallLauncher,
) -> Option<UpdateDialog> {
    let window_overlay = parent.child().and_downcast::<gtk::Overlay>()?;
    let blurred_root = window_overlay.child().and_downcast::<BlurBin>();
    if let Some(root) = blurred_root.as_ref() {
        root.set_blurred(true);
    }
    let layout = dialog_layout(release);
    let (status, progress) = append_dialog_body(&layout.body, release);
    let core = DialogCore {
        view: DialogView {
            status,
            progress,
            action: layout.confirm,
            cancel: layout.cancel,
            close: layout.close,
        },
        host: DialogHost {
            overlay: window_overlay.clone(),
            root: blurred_root,
        },
        phase: Rc::new(Cell::new(UpdateDialogPhase::Ready)),
        cancel_handle: Rc::new(RefCell::new(None)),
    };
    let layer = modal_layer_with_backdrop(&layout.content, {
        let core = core.clone();
        Rc::new(move |layer: &gtk::Box| core.close_dialog(layer))
    });
    window_overlay.add_overlay(&layer);
    core.view.action.grab_focus();
    let escape = wire_dismissal(&core, &layer);
    let flow = DialogFlow {
        core: core.clone(),
        layer: layer.clone(),
        offer: DialogOffer {
            install,
            install_guard,
            launcher,
            download_page: updates_by_hand().then(|| release.url.clone()),
        },
        application: parent.application(),
    };
    core.view
        .action
        .connect_clicked(move |button| flow.on_action_clicked(button));
    Some(UpdateDialog {
        layer,
        cancel: core.view.cancel,
        close: core.view.close,
        action: core.view.action,
        status: core.view.status,
        escape,
    })
}

fn dialog_layout(release: &ReleaseMetadata) -> ModalLayout {
    let title = rust_i18n::t!("Strata v%{value1} is available", value1 = release.version);
    let subtitle = rust_i18n::t!(
        "Installed v%{value1}  →  Available v%{value2}",
        value1 = crate::build_info::installed_version(),
        value2 = release.version
    );
    let layout = modal_layout(
        icons::DOWNLOADS,
        &title,
        &subtitle,
        &offer_label("Download update"),
    );
    layout.content.add_css_class("update-dialog");
    layout.content.set_size_request(560, -1);
    layout
}

/// Fills the dialog body and returns its status label and progress bar.
fn append_dialog_body(
    body: &gtk::Box,
    release: &ReleaseMetadata,
) -> (gtk::Label, gtk::ProgressBar) {
    let notes_heading = gtk::Label::new(Some(&crate::i18n::tr("What's new")));
    notes_heading.add_css_class("release-notes-title");
    notes_heading.set_xalign(0.0);
    let notes_scroll = release_notes_scroller(release);
    let fallback =
        gtk::LinkButton::with_label(&release.url, &crate::i18n::tr("View release on GitHub"));
    fallback.set_has_tooltip(false);
    fallback.add_css_class("release-notes-fallback");
    fallback.set_halign(gtk::Align::Start);
    let by_hand = updates_by_hand();
    // The dialog's own button opens the same page.
    fallback.set_visible(!by_hand);
    let status = gtk::Label::new(Some(&crate::i18n::tr(if by_hand {
        "SFE is running from an AppImage, which it cannot replace by itself. Download the new one and use it instead of this file."
    } else {
        "SFE downloads the update and checks it, then asks for an administrator password to install it."
    })));
    status.add_css_class("update-dialog-status");
    status.set_xalign(0.0);
    status.set_wrap(true);
    let progress = gtk::ProgressBar::new();
    progress.add_css_class("update-dialog-progress");
    progress.set_fraction(0.0);
    progress.set_visible(false);
    body.append(&notes_heading);
    body.append(&notes_scroll);
    body.append(&fallback);
    body.append(&status);
    body.append(&crate::ui::block_bar::with_blocks(&progress));
    (status, progress)
}

fn release_notes_scroller(release: &ReleaseMetadata) -> gtk::ScrolledWindow {
    let notes = gtk::Box::new(gtk::Orientation::Vertical, 6);
    if release.note_blocks.is_empty() {
        set_release_notes_message(
            &notes,
            &crate::i18n::tr(
                "No release notes were provided. Review this release on GitHub before continuing.",
            ),
        );
    } else {
        set_release_note_blocks(&notes, &release.note_blocks);
    }
    let notes_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .min_content_height(120)
        .max_content_height(300)
        .propagate_natural_height(true)
        .child(&notes)
        .build();
    notes_scroll.add_css_class("update-dialog-notes");
    notes_scroll
}

/// Cancel, the close button, and Escape all run the phase-aware close.
fn wire_dismissal(core: &DialogCore, layer: &gtk::Box) -> gtk::EventControllerKey {
    for button in [&core.view.cancel, &core.view.close] {
        let core = core.clone();
        let layer = layer.clone();
        button.connect_clicked(move |_| core.close_dialog(&layer));
    }
    let core = core.clone();
    let escape_layer = layer.clone();
    close_on_escape(layer, move || core.close_dialog(&escape_layer))
}

impl DialogFlow {
    fn dismiss(&self, button: &gtk::Button) {
        self.core.host.dismiss(&self.layer);
        button.set_sensitive(false);
    }

    fn on_action_clicked(&self, button: &gtk::Button) {
        match self.core.phase.get() {
            UpdateDialogPhase::Installed => {
                restart(self.application.as_ref());
                button.set_sensitive(false);
                return;
            }
            UpdateDialogPhase::Failed | UpdateDialogPhase::Cancelled => {
                self.dismiss(button);
                return;
            }
            UpdateDialogPhase::Downloading | UpdateDialogPhase::Finalizing => return,
            UpdateDialogPhase::Ready => {}
        }
        if let Some(page) = &self.offer.download_page {
            if open_download_page(button, page, &self.core.view.status) {
                self.dismiss(button);
            }
            return;
        }
        self.start_download(button);
    }

    fn start_download(&self, button: &gtk::Button) {
        let view = &self.core.view;
        self.core.phase.set(UpdateDialogPhase::Downloading);
        button.set_sensitive(false);
        view.progress.set_visible(true);
        view.status.set_text(&crate::i18n::tr("Starting download…"));
        let outcome = start_install(
            &self.offer.install_guard,
            self.offer.install.clone(),
            &self.offer.launcher,
            self.install_callbacks(button),
        );
        match outcome {
            Ok(handle) => *self.core.cancel_handle.borrow_mut() = Some(handle),
            Err(_request) => {
                self.core.phase.set(UpdateDialogPhase::Ready);
                view.status.set_text(&crate::i18n::tr(
                    "Another install is already running — try again shortly.",
                ));
                view.progress.set_visible(false);
                button.set_sensitive(true);
            }
        }
    }

    fn install_callbacks(&self, button: &gtk::Button) -> InstallCallbacks {
        InstallCallbacks {
            on_progress: Box::new({
                let core = self.core.clone();
                move |event| core.apply_progress(event)
            }),
            on_installed: Box::new({
                let (core, action) = (self.core.clone(), button.clone());
                move || {
                    let _taken = core.cancel_handle.borrow_mut().take();
                    core.phase.set(UpdateDialogPhase::Installed);
                    core.view.progress.set_fraction(1.0);
                    core.view
                        .status
                        .set_text(&crate::i18n::tr("Update installed — restart to apply"));
                    action.set_label(&crate::i18n::tr("Restart now"));
                    action.add_css_class("suggested-action");
                    action.set_sensitive(true);
                    // Restart can fail; leave a way to close the dialog.
                    core.view.set_dismissible(true);
                    restart_application(&action);
                }
            }),
            on_cancelled: Box::new({
                let (core, layer) = (self.core.clone(), self.layer.clone());
                move || {
                    let _taken = core.cancel_handle.borrow_mut().take();
                    core.phase.set(UpdateDialogPhase::Cancelled);
                    core.host.dismiss(&layer);
                }
            }),
            on_failed: Box::new({
                let (core, action) = (self.core.clone(), button.clone());
                move |message| {
                    let _taken = core.cancel_handle.borrow_mut().take();
                    core.phase.set(UpdateDialogPhase::Failed);
                    core.view.set_dismissible(true);
                    core.show_install_failure(message);
                    action.set_label(&crate::i18n::tr("Close"));
                    action.set_sensitive(true);
                }
            }),
        }
    }
}

impl DialogCore {
    /// The dialog's progress wording, fuller than the update row's.
    fn apply_progress(&self, event: InstallProgress) {
        let view = &self.view;
        match event {
            InstallProgress::Downloading { downloaded, total } => {
                view.status
                    .set_text(&download_status(&view.progress, downloaded, total));
            }
            InstallProgress::Verifying => {
                view.status.set_text(&crate::i18n::tr("Verifying update…"));
            }
            InstallProgress::Installing => {
                view.progress.set_fraction(1.0);
                view.status.set_text(&crate::i18n::tr("Installing update…"));
            }
            InstallProgress::Finalizing => {
                if self.phase.get() == UpdateDialogPhase::Downloading {
                    self.enter_finalizing();
                }
            }
        }
    }

    fn show_install_failure(&self, message: Option<String>) {
        match message {
            Some(message) => {
                self.view.status.set_text(&rust_i18n::t!(
                    "Couldn't install update: %{message}",
                    message = crate::services::error_detail(message)
                ));
                self.view.progress.add_css_class("error");
            }
            None => self
                .view
                .status
                .set_text(&crate::i18n::tr("Couldn't install update")),
        }
    }
}

/// Advances `progress` for a download event and returns its status text.
fn download_status(progress: &gtk::ProgressBar, downloaded: u64, total: Option<u64>) -> String {
    if let Some(total) = total.filter(|total| *total > 0) {
        let fraction = (downloaded as f64 / total as f64).clamp(0.0, 1.0);
        progress.set_fraction(fraction);
        rust_i18n::t!(
            "Downloading… %{value1}%  (%{value2} of %{value3} MB)",
            value1 = format!("{:.0}", fraction * 100.0),
            value2 = crate::i18n::decimal(downloaded as f64 / 1_048_576.0, 1),
            value3 = crate::i18n::decimal(total as f64 / 1_048_576.0, 1)
        )
        .into_owned()
    } else {
        crate::ui::block_bar::pulse(progress);
        rust_i18n::t!(
            "Downloading… %{value1} MB",
            value1 = crate::i18n::decimal(downloaded as f64 / 1_048_576.0, 1)
        )
        .into_owned()
    }
}
