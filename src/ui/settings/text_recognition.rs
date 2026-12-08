// SPDX-License-Identifier: MIT

//! The text recognition row: the Ocrs models are fetched only when the user asks, and
//! having them is what turns on Recognize Text.

use std::{path::PathBuf, rc::Rc};

use gtk::prelude::*;

use super::theme::downloads::{self, RowActions, Running};
use crate::services::text_recognition::{self, DownloadError};

const TITLE: &str = "Recognize text in pictures";

#[derive(Clone)]
struct ModelsRow {
    directory: Rc<PathBuf>,
    detail: gtk::Label,
    actions: RowActions,
    running: Running,
}

pub(super) fn append_text_recognition(group: &gtk::Box) {
    group.append(&models_row(text_recognition::directory()).0);
}

fn models_row(directory: PathBuf) -> (gtk::Box, ModelsRow) {
    let row = ModelsRow {
        directory: Rc::new(directory),
        detail: gtk::Label::new(None),
        actions: RowActions::standalone(&crate::i18n::tr(TITLE)),
        running: Running::default(),
    };
    let widget = super::control_row(
        TITLE,
        "Adds Recognize Text to the menu of pictures. It reads Latin-script text on this computer with the Ocrs models, which are downloaded only when you choose Download and checked against a pinned fingerprint.",
        &row.actions.widget(),
    );
    row.detail.add_css_class("settings-option-description");
    row.detail.set_xalign(0.0);
    row.detail.set_wrap(true);
    if let Some(copy) = widget.first_child().and_downcast::<gtk::Box>() {
        copy.append(&row.detail);
    }
    let state = row.clone();
    row.actions.main.connect_clicked(move |_| state.act());
    let state = row.clone();
    row.actions.remove.connect_clicked(move |_| state.remove());
    row.show_idle(None);
    (widget, row)
}

impl ModelsRow {
    fn installed(&self) -> bool {
        text_recognition::is_installed(&self.directory)
    }

    /// Shows the size and the models' licence, or `note` in their place.
    fn show_idle(&self, note: Option<&str>) {
        let detail = match note {
            Some(note) => note.to_owned(),
            None => rust_i18n::t!(
                "%{size}. Ocrs models, trained on the HierText dataset by Google Research; CC BY-SA 4.0.",
                size = crate::i18n::file_size(text_recognition::download_size())
            )
            .into_owned(),
        };
        self.detail.set_text(&detail);
        let installed = self.installed();
        self.actions.set_removable(installed);
        if installed {
            self.actions.show_status("Installed");
        } else {
            self.actions.show_button("Download");
        }
    }

    fn act(&self) {
        if self.running.is_running() {
            self.running.cancel();
        } else if !self.installed() {
            self.start();
        }
    }

    fn start(&self) {
        self.actions.set_removable(false);
        self.actions.show_button("Cancel");
        self.detail.set_text(&crate::i18n::tr("Connecting…"));
        let directory = self.directory.as_ref().clone();
        let (progress, done) = (self.clone(), self.clone());
        self.running.start(
            move |cancel, report| {
                text_recognition::download(&directory, cancel, &mut |bytes, total| {
                    report((bytes, total));
                })
            },
            move |(bytes, total)| {
                progress
                    .detail
                    .set_text(&downloads::percent_text(bytes, total))
            },
            move |result| done.finish(result),
        );
    }

    fn finish(&self, result: Result<(), DownloadError>) {
        let note = match result {
            Ok(()) => crate::i18n::tr("Downloaded. Recognize Text is now in the menu of pictures."),
            Err(error) => downloads::failure_text(error, |detail| {
                rust_i18n::t!("Could not download the models: %{error}", error = detail)
                    .into_owned()
            }),
        };
        self.show_idle(Some(&note));
    }

    fn remove(&self) {
        let directory = self.directory.as_ref().clone();
        let row = self.clone();
        crate::ui::theme::run_io(
            move || text_recognition::remove(&directory),
            move |removed| match removed {
                Ok(()) => row.show_idle(None),
                Err(error) => row.show_idle(Some(&rust_i18n::t!(
                    "Could not remove the models: %{error}",
                    error = crate::services::io_error_detail(&error)
                ))),
            },
        );
    }
}

#[cfg(test)]
mod tests;
