// SPDX-License-Identifier: MIT

//! Send to… Email and Bluetooth, which other programs carry out.

use std::{cell::Cell, fs::File, os::fd::OwnedFd, path::PathBuf, rc::Rc};

use ashpd::desktop::email::EmailRequest;
use gtk::{gio, glib};

use super::ViewState;
use crate::{
    i18n::tr,
    model::FileEntry,
    services::{hand_over, hand_over::Ways},
    ui::{modal::show_error_dialog, terminal::spawn_reaped},
};

thread_local! {
    static WAYS: Cell<Ways> = const { Cell::new(Ways { email: false, bluetooth: false }) };
}

/// What was found last. Looking takes file reads, so it happens in the background and the
/// next menu shows a program or adapter that was added since.
pub(super) fn ways() -> Ways {
    refresh_ways();
    WAYS.get()
}

pub(super) fn refresh_ways() {
    glib::spawn_future_local(async {
        if let Ok(found) = gio::spawn_blocking(find_ways).await {
            WAYS.set(found);
        }
    });
}

/// Tests must not depend on the programs of the computer they run on.
fn find_ways() -> Ways {
    if cfg!(test) {
        Ways::default()
    } else {
        Ways::find()
    }
}

/// The paths of `entries` when they are all files on this computer.
pub(super) fn files_of(entries: &[FileEntry]) -> Option<Vec<PathBuf>> {
    entries
        .iter()
        .map(|entry| {
            let path = entry.location.native_path()?;
            (!entry.is_directory()).then(|| path.to_owned())
        })
        .collect::<Option<Vec<_>>>()
        .filter(|files| !files.is_empty())
}

fn attachments(files: &[PathBuf]) -> std::io::Result<Vec<OwnedFd>> {
    files
        .iter()
        .map(|file| File::open(file).map(OwnedFd::from))
        .collect()
}

async fn compose(files: Vec<PathBuf>) -> Result<(), String> {
    let opened = files.clone();
    let attached = gio::spawn_blocking(move || attachments(&opened))
        .await
        .map_err(|_| crate::services::UNEXPECTED_SYSTEM_ERROR.to_owned())?
        .map_err(|error| crate::services::io_error_message(&error))?;
    let request = EmailRequest::default().attach_multiple(attached);
    match request.send().await.and_then(|sent| sent.response()) {
        Ok(()) | Err(ashpd::Error::Response(ashpd::desktop::ResponseError::Cancelled)) => Ok(()),
        Err(error) => {
            tracing::debug!(%error, "the portal could not open the mail program");
            spawn_reaped(move || start(hand_over::email_command(&files)?)).await
        }
    }
}

fn start(mut command: std::process::Command) -> Result<std::process::Child, String> {
    command
        .spawn()
        .map_err(|error| crate::services::io_error_message(&error))
}

impl ViewState {
    pub(super) fn send_by_email(self: &Rc<Self>, files: Vec<PathBuf>) {
        self.report_hand_over("Unable to open the mail program", compose(files));
    }

    pub(super) fn send_by_bluetooth(self: &Rc<Self>, files: Vec<PathBuf>) {
        let sending = spawn_reaped(move || start(hand_over::bluetooth_command(&files)?));
        self.report_hand_over("Unable to send over Bluetooth", sending);
    }

    fn report_hand_over(
        &self,
        title: &'static str,
        sending: impl Future<Output = Result<(), String>> + 'static,
    ) {
        let overlay = gtk::prelude::ObjectExt::downgrade(&self.overlay);
        glib::spawn_future_local(async move {
            if let (Err(error), Some(overlay)) = (sending.await, overlay.upgrade()) {
                show_error_dialog(&overlay, &tr(title), &tr(&error));
            }
        });
    }
}
