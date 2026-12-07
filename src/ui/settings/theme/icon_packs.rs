// SPDX-License-Identifier: MIT

//! The Icon pack list: Lucide comes with SFE; other packs are downloaded only when chosen,
//! checked against their pins, and replace the interface icons they have.

use std::{path::PathBuf, rc::Rc};

use gtk::prelude::*;

use super::downloads::{self, Running};
use crate::{
    services::icon_packs::{self, IconPack},
    ui::preferences::PreferenceManager,
};

#[derive(Clone)]
struct PackRow {
    pack: Option<&'static IconPack>,
    directory: Rc<PathBuf>,
    preferences: Rc<PreferenceManager>,
    detail: gtk::Label,
    choose: gtk::Button,
    action: gtk::Button,
    cancel: gtk::Button,
    running: Running,
}

pub(super) fn append_icon_packs(content: &gtk::Box, preferences: &Rc<PreferenceManager>) {
    icon_pack_rows(
        content,
        preferences,
        icon_packs::directory(),
        icon_packs::packs(),
    );
}

fn icon_pack_rows(
    content: &gtk::Box,
    preferences: &Rc<PreferenceManager>,
    directory: PathBuf,
    packs: &'static [IconPack],
) -> Vec<PackRow> {
    let group = super::super::settings_group(content, "INTERFACE ICONS");
    let (heading, placeholder) = super::super::settings_option(
        "Icon pack",
        "Lucide comes with SFE. Other packs are downloaded only when you choose one and checked against a pinned fingerprint; icons a pack lacks stay Lucide.",
        false,
    );
    heading.remove(&placeholder);
    group.append(&heading);
    let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
    list.add_css_class("font-download-list");
    super::super::search::tag(&list, "Icon pack");
    group.append(&list);
    let directory = Rc::new(directory);
    let rows: Vec<PackRow> = std::iter::once(None)
        .chain(packs.iter().map(Some))
        .map(|pack| PackRow::new(pack, &directory, preferences))
        .collect();
    for row in &rows {
        list.append(&row.widget());
    }
    rows
}

impl PackRow {
    fn new(
        pack: Option<&'static IconPack>,
        directory: &Rc<PathBuf>,
        preferences: &Rc<PreferenceManager>,
    ) -> Self {
        let row = Self {
            pack,
            directory: directory.clone(),
            preferences: preferences.clone(),
            detail: gtk::Label::new(None),
            choose: gtk::Button::new(),
            action: gtk::Button::new(),
            cancel: gtk::Button::with_label(&crate::i18n::tr("Cancel")),
            running: Running::default(),
        };
        row.detail.add_css_class("settings-option-description");
        row.detail.set_xalign(0.0);
        for button in [&row.choose, &row.action, &row.cancel] {
            button.add_css_class("settings-action-button");
            button.set_valign(gtk::Align::Center);
        }
        let state = row.clone();
        row.choose.connect_clicked(move |_| state.use_pack());
        let state = row.clone();
        row.action.connect_clicked(move |_| state.act());
        let state = row.clone();
        row.cancel.connect_clicked(move |_| state.running.cancel());
        let state = row.clone();
        preferences.bind_preference(
            &row.choose,
            PreferenceManager::interface_icon_pack,
            move |_, chosen| state.show_chosen(chosen.as_deref()),
        );
        row.show_idle(None);
        row
    }

    fn widget(&self) -> gtk::Box {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        row.add_css_class("font-download-row");
        let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
        text.set_hexpand(true);
        let name = gtk::Label::new(Some(self.pack.map_or("Lucide", |pack| pack.name.as_str())));
        name.set_xalign(0.0);
        text.append(&name);
        text.append(&self.detail);
        row.append(&text);
        row.append(&self.cancel);
        row.append(&self.action);
        row.append(&self.choose);
        row
    }

    fn id(&self) -> Option<&'static str> {
        self.pack.map(|pack| pack.id.as_str())
    }

    fn installed(&self) -> bool {
        self.pack
            .is_none_or(|pack| icon_packs::is_installed(pack, &self.directory))
    }

    fn show_chosen(&self, chosen: Option<&str>) {
        let in_use = chosen == self.id();
        self.choose
            .set_label(&crate::i18n::tr(if in_use { "In use" } else { "Use" }));
        self.choose.set_sensitive(!in_use);
        self.choose
            .set_visible(self.installed() && !self.cancel.is_visible());
    }

    /// Shows the licence and size, or `note` in their place.
    fn show_idle(&self, note: Option<&str>) {
        let detail = match (note, self.pack) {
            (Some(note), _) => note.to_owned(),
            (None, None) => crate::i18n::tr("Bundled with SFE · ISC"),
            (None, Some(pack)) => format!(
                "{} · {}",
                pack.license,
                crate::i18n::file_size(pack.download_size())
            ),
        };
        self.detail.set_text(&detail);
        self.action.set_label(&crate::i18n::tr(if self.installed() {
            "Remove"
        } else {
            "Download"
        }));
        self.action.set_visible(self.pack.is_some());
        self.cancel.set_visible(false);
        self.show_chosen(self.preferences.interface_icon_pack().as_deref());
    }

    fn use_pack(&self) {
        self.preferences
            .set_interface_icon_pack(self.id().map(str::to_owned));
    }

    fn act(&self) {
        if self.installed() {
            self.remove();
        } else {
            self.start();
        }
    }

    fn start(&self) {
        let Some(pack) = self.pack else {
            return;
        };
        self.action.set_visible(false);
        self.choose.set_visible(false);
        self.cancel.set_visible(true);
        self.detail.set_text(&crate::i18n::tr("Connecting…"));
        let directory = self.directory.as_ref().clone();
        let (progress, done) = (self.clone(), self.clone());
        self.running.start(
            move |cancel, report| {
                icon_packs::download(pack, &directory, cancel, &mut |icons, total| {
                    report((icons as u64, total as u64));
                })
            },
            move |(icons, total)| {
                progress
                    .detail
                    .set_text(&downloads::percent_text(icons, total))
            },
            move |result| done.finish(result),
        );
    }

    fn finish(&self, result: Result<(), icon_packs::DownloadError>) {
        match result {
            Ok(()) => {
                self.show_idle(Some(&crate::i18n::tr("Downloaded and in use.")));
                if self.preferences.interface_icon_pack().as_deref() == self.id() {
                    crate::ui::theme::ThemeManager::shared().reload_icon_pack();
                } else {
                    self.use_pack();
                }
            }
            Err(error) => self.show_idle(Some(&downloads::failure_text(error, |detail| {
                rust_i18n::t!("Could not download the icon pack: %{error}", error = detail)
                    .into_owned()
            }))),
        }
    }

    fn remove(&self) {
        let Some(pack) = self.pack else {
            return;
        };
        let directory = self.directory.as_ref().clone();
        let row = self.clone();
        crate::ui::theme::run_io(
            move || icon_packs::remove(pack, &directory),
            move |removed| match removed {
                Ok(()) => row.after_removal(),
                Err(error) => row.show_idle(Some(&rust_i18n::t!(
                    "Could not remove the icon pack: %{error}",
                    error = crate::services::io_error_detail(&error)
                ))),
            },
        );
    }

    fn after_removal(&self) {
        if self.preferences.interface_icon_pack().as_deref() == self.id() {
            self.preferences.set_interface_icon_pack(None);
            self.show_idle(Some(&crate::i18n::tr(
                "Removed. The interface icons are back to Lucide.",
            )));
        } else {
            self.show_idle(None);
        }
    }
}

#[cfg(test)]
mod tests;
