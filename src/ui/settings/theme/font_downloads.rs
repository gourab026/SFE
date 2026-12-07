// SPDX-License-Identifier: MIT

//! The Download fonts list: free fonts fetched only when the user picks one, checked
//! against the catalog's pins, and loaded at the next start.

use std::{path::PathBuf, rc::Rc};

use gtk::prelude::*;

use super::downloads::{self, Running};
use crate::{
    services::font_catalog::{self, CatalogFont, DownloadError, FontGroup},
    ui::preferences::PreferenceManager,
};

const GROUPS: [(FontGroup, &str); 4] = [
    (FontGroup::Interface, "Interface fonts"),
    (FontGroup::Monospace, "Monospace fonts"),
    (FontGroup::Pixel, "Pixel fonts"),
    (FontGroup::Noto, "Fonts for every script (Noto)"),
];

#[derive(Clone)]
struct FontRow {
    font: &'static CatalogFont,
    directory: Rc<PathBuf>,
    preferences: Rc<PreferenceManager>,
    detail: gtk::Label,
    action: gtk::Button,
    cancel: gtk::Button,
    running: Running,
}

pub(super) fn append_font_downloads(group: &gtk::Box, preferences: &Rc<PreferenceManager>) {
    let directory = font_catalog::directory(&crate::services::user_fonts::directory());
    font_downloads(group, preferences, directory, font_catalog::catalog());
}

fn font_downloads(
    group: &gtk::Box,
    preferences: &Rc<PreferenceManager>,
    directory: PathBuf,
    fonts: &'static [CatalogFont],
) -> Vec<FontRow> {
    let toggle = gtk::Button::with_label(&crate::i18n::tr("Show fonts"));
    toggle.add_css_class("settings-action-button");
    toggle.set_valign(gtk::Align::Center);
    group.append(&super::super::control_row(
        "Download fonts",
        "Free fonts from their own projects, fetched only when you choose one and checked against a pinned fingerprint. They load after SFE restarts.",
        &toggle,
    ));
    let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
    list.add_css_class("font-download-list");
    let revealer = gtk::Revealer::builder()
        .child(&list)
        .transition_type(gtk::RevealerTransitionType::SlideDown)
        .build();
    group.append(&revealer);
    toggle.connect_clicked(move |toggle| {
        let shown = !revealer.reveals_child();
        revealer.set_reveal_child(shown);
        toggle.set_label(&crate::i18n::tr(if shown {
            "Hide fonts"
        } else {
            "Show fonts"
        }));
    });
    let directory = Rc::new(directory);
    let mut rows = Vec::new();
    for (kind, heading) in GROUPS {
        let title = gtk::Label::new(Some(&crate::i18n::tr(heading)));
        title.add_css_class("font-download-heading");
        title.set_xalign(0.0);
        list.append(&title);
        for font in fonts.iter().filter(|font| font.group == kind) {
            let row = FontRow::new(font, &directory, preferences);
            list.append(&row.widget());
            rows.push(row);
        }
    }
    rows
}

impl FontRow {
    fn new(
        font: &'static CatalogFont,
        directory: &Rc<PathBuf>,
        preferences: &Rc<PreferenceManager>,
    ) -> Self {
        let row = Self {
            font,
            directory: directory.clone(),
            preferences: preferences.clone(),
            detail: gtk::Label::new(None),
            action: gtk::Button::new(),
            cancel: gtk::Button::with_label(&crate::i18n::tr("Cancel")),
            running: Running::default(),
        };
        row.detail.add_css_class("settings-option-description");
        row.detail.set_xalign(0.0);
        row.action.add_css_class("settings-action-button");
        row.cancel.add_css_class("settings-action-button");
        let state = row.clone();
        row.action.connect_clicked(move |_| state.act());
        let state = row.clone();
        row.cancel.connect_clicked(move |_| state.stop());
        row.show_idle(None);
        row
    }

    fn widget(&self) -> gtk::Box {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        row.add_css_class("font-download-row");
        let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
        text.set_hexpand(true);
        let name = gtk::Label::new(Some(&self.font.family));
        name.set_xalign(0.0);
        text.append(&name);
        text.append(&self.detail);
        row.append(&text);
        row.append(&self.cancel);
        row.append(&self.action);
        row
    }

    fn installed(&self) -> bool {
        font_catalog::is_installed(self.font, &self.directory)
    }

    /// Shows the licence and size, or `note` in their place.
    fn show_idle(&self, note: Option<&str>) {
        let installed = self.installed();
        let detail = match note {
            Some(note) => note.to_owned(),
            None => format!(
                "{} · {}",
                self.font.license,
                crate::i18n::file_size(self.font.download_size())
            ),
        };
        self.detail.set_text(&detail);
        self.action.set_label(&crate::i18n::tr(if installed {
            "Remove"
        } else {
            "Download"
        }));
        self.action.set_visible(true);
        self.cancel.set_visible(false);
    }

    fn act(&self) {
        if self.installed() {
            self.remove();
        } else {
            self.start();
        }
    }

    fn start(&self) {
        self.action.set_visible(false);
        self.cancel.set_visible(true);
        self.detail.set_text(&crate::i18n::tr("Connecting…"));
        let font = self.font;
        let directory = self.directory.as_ref().clone();
        let (progress, done) = (self.clone(), self.clone());
        self.running.start(
            move |cancel, report| {
                font_catalog::download(font, &directory, cancel, &mut |bytes, total| {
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
            Ok(()) => crate::i18n::tr("Downloaded. Restart SFE to use it."),
            Err(error) => downloads::failure_text(error, |detail| {
                rust_i18n::t!("Could not download the font: %{error}", error = detail).into_owned()
            }),
        };
        self.show_idle(Some(&note));
    }

    fn stop(&self) {
        self.running.cancel();
    }

    fn remove(&self) {
        let font = self.font;
        let directory = self.directory.as_ref().clone();
        let row = self.clone();
        crate::ui::theme::run_io(
            move || font_catalog::remove(font, &directory),
            move |removed| match removed {
                Ok(()) => row.after_removal(),
                Err(error) => row.show_idle(Some(&rust_i18n::t!(
                    "Could not change the font files: %{error}",
                    error = crate::services::io_error_detail(&error)
                ))),
            },
        );
    }

    fn after_removal(&self) {
        let chosen = self.preferences.interface_font();
        if chosen.as_deref() == Some(self.font.family.as_str()) {
            self.preferences.set_interface_font(None);
            self.show_idle(Some(&crate::i18n::tr(
                "Removed. The interface font is back to the default.",
            )));
        } else {
            self.show_idle(None);
        }
    }
}

#[cfg(test)]
mod tests;
