// SPDX-License-Identifier: MIT

//! The model line inside a feature's row: its size and licence, with Download,
//! then Installed and a delete button. SFE downloads a model only when the user
//! asks; having it is what makes the feature available.

use std::{
    io,
    path::{Path, PathBuf},
    rc::Rc,
};

use gtk::prelude::*;

use super::theme::downloads::{self, RowActions, Running};
use crate::services::pinned_download::{DownloadCancel, DownloadError};

/// Downloads into a folder, reporting bytes done and the total.
type Download = fn(&Path, &DownloadCancel, &mut dyn FnMut(u64, u64)) -> Result<(), DownloadError>;

/// What one model line says and how it manages the model's files.
pub(super) struct ModelRowSpec {
    /// Names the model to screen readers on the line's buttons.
    pub(super) name: &'static str,
    /// The model's origin and licence, after its size.
    pub(super) licence: &'static str,
    pub(super) directory: fn() -> PathBuf,
    pub(super) is_installed: fn(&Path) -> bool,
    pub(super) download_size: fn() -> u64,
    pub(super) download: Download,
    pub(super) remove: fn(&Path) -> io::Result<()>,
}

#[derive(Clone)]
struct ModelsRow {
    spec: &'static ModelRowSpec,
    directory: Rc<PathBuf>,
    detail: gtk::Label,
    actions: RowActions,
    running: Running,
}

/// The model line, for the feature row to place under its description.
pub(super) fn model_line(spec: &'static ModelRowSpec) -> gtk::Box {
    models_row(spec, (spec.directory)()).0
}

fn models_row(spec: &'static ModelRowSpec, directory: PathBuf) -> (gtk::Box, ModelsRow) {
    let row = ModelsRow {
        spec,
        directory: Rc::new(directory),
        detail: gtk::Label::new(None),
        actions: RowActions::standalone(&crate::i18n::tr(spec.name)),
        running: Running::default(),
    };
    let widget = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    widget.add_css_class("settings-model-line");
    row.detail.add_css_class("settings-option-description");
    row.detail.set_xalign(0.0);
    row.detail.set_wrap(true);
    row.detail.set_hexpand(true);
    widget.append(&row.detail);
    let actions = row.actions.widget();
    actions.set_valign(gtk::Align::Center);
    widget.append(&actions);
    let state = row.clone();
    row.actions.main.connect_clicked(move |_| state.act());
    let state = row.clone();
    row.actions.remove.connect_clicked(move |_| state.remove());
    row.show_idle(None);
    (widget, row)
}

impl ModelsRow {
    fn installed(&self) -> bool {
        (self.spec.is_installed)(&self.directory)
    }

    /// Shows the size and the models' licence, or `note` in their place.
    fn show_idle(&self, note: Option<&str>) {
        let detail = match note {
            Some(note) => note.to_owned(),
            None => rust_i18n::t!(
                self.spec.licence,
                size = crate::i18n::file_size((self.spec.download_size)())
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
        let download = self.spec.download;
        self.running.start(
            move |cancel, report| {
                download(&directory, cancel, &mut |bytes, total| {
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

    /// A finished download shows the usual size and licence beside Installed;
    /// only a failure leaves a note.
    fn finish(&self, result: Result<(), DownloadError>) {
        let note = result.err().map(|error| {
            downloads::failure_text(error, |detail| {
                rust_i18n::t!("Could not download the models: %{error}", error = detail)
                    .into_owned()
            })
        });
        self.show_idle(note.as_deref());
    }

    fn remove(&self) {
        let directory = self.directory.as_ref().clone();
        let row = self.clone();
        let remove = self.spec.remove;
        crate::ui::theme::run_io(
            move || remove(&directory),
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
