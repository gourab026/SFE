// SPDX-License-Identifier: MIT

//! The row of a model SFE downloads only when the user asks; having it is what
//! makes the feature that uses it available.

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

/// What one model row says and how it manages the model's files.
pub(super) struct ModelRowSpec {
    pub(super) title: &'static str,
    pub(super) description: &'static str,
    /// The model's origin and licence, after its size.
    pub(super) licence: &'static str,
    pub(super) downloaded: &'static str,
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

pub(super) fn append_model_row(group: &gtk::Box, spec: &'static ModelRowSpec) {
    group.append(&models_row(spec, (spec.directory)()).0);
}

fn models_row(spec: &'static ModelRowSpec, directory: PathBuf) -> (gtk::Box, ModelsRow) {
    let row = ModelsRow {
        spec,
        directory: Rc::new(directory),
        detail: gtk::Label::new(None),
        actions: RowActions::standalone(&crate::i18n::tr(spec.title)),
        running: Running::default(),
    };
    let widget = super::control_row(spec.title, spec.description, &row.actions.widget());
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

    fn finish(&self, result: Result<(), DownloadError>) {
        let note = match result {
            Ok(()) => crate::i18n::tr(self.spec.downloaded),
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
