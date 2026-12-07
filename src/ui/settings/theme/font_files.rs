// SPDX-License-Identifier: MIT

//! The Font files row: font files the user adds for SFE alone. They load at the next
//! start, so the row says when a restart is needed.

use std::{cell::RefCell, path::PathBuf, rc::Rc};

use gtk::{gio, prelude::*};

use crate::{
    services::user_fonts::{self, UserFont},
    ui::preferences::PreferenceManager,
};

#[derive(Clone)]
struct FontFiles {
    root: Rc<PathBuf>,
    preferences: Rc<PreferenceManager>,
    list: gtk::Box,
    status: gtk::Label,
    fonts: Rc<RefCell<Vec<UserFont>>>,
}

pub(super) fn append_font_files(group: &gtk::Box, preferences: &Rc<PreferenceManager>) {
    font_files_row(group, preferences, user_fonts::directory());
}

fn font_files_row(
    group: &gtk::Box,
    preferences: &Rc<PreferenceManager>,
    root: PathBuf,
) -> FontFiles {
    let add = gtk::Button::with_label(&crate::i18n::tr("Add font file"));
    add.add_css_class("settings-action-button");
    add.set_valign(gtk::Align::Center);
    group.append(&super::super::control_row(
        "Font files",
        "Add .ttf, .otf or .ttc files for SFE alone. New fonts appear under Interface font after SFE restarts.",
        &add,
    ));
    let row = FontFiles {
        root: Rc::new(root),
        preferences: preferences.clone(),
        list: gtk::Box::new(gtk::Orientation::Vertical, 4),
        status: gtk::Label::new(None),
        fonts: Rc::default(),
    };
    row.list.add_css_class("font-file-list");
    row.status.add_css_class("theme-transfer-status");
    row.status.set_xalign(0.0);
    row.status.set_wrap(true);
    row.status.set_visible(false);
    group.append(&row.list);
    group.append(&row.status);
    let state = row.clone();
    add.connect_clicked(move |button| state.choose(button));
    row.reload();
    row
}

impl FontFiles {
    fn reload(&self) {
        let root = self.root.as_ref().clone();
        let row = self.clone();
        crate::ui::theme::run_io(
            move || Ok(user_fonts::list(&root)),
            move |listed| row.show(listed.unwrap_or_default()),
        );
    }

    fn show(&self, fonts: Vec<UserFont>) {
        while let Some(child) = self.list.first_child() {
            self.list.remove(&child);
        }
        for font in &fonts {
            self.list.append(&self.font_row(font));
        }
        self.list.set_visible(!fonts.is_empty());
        self.fonts.replace(fonts);
    }

    fn font_row(&self, font: &UserFont) -> gtk::Box {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        row.add_css_class("font-file-row");
        let name = gtk::Label::new(Some(&font.families.join(", ")));
        name.set_xalign(0.0);
        name.set_hexpand(true);
        name.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let file = gtk::Label::new(
            font.path
                .file_name()
                .map(|name| name.to_string_lossy())
                .as_deref(),
        );
        file.add_css_class("settings-option-description");
        let remove = gtk::Button::with_label(&crate::i18n::tr("Remove"));
        remove.add_css_class("settings-action-button");
        row.append(&name);
        row.append(&file);
        row.append(&remove);
        let state = self.clone();
        let font = font.clone();
        remove.connect_clicked(move |_| state.remove(font.clone()));
        row
    }

    fn choose(&self, button: &gtk::Button) {
        let window = button.root().and_downcast::<gtk::Window>();
        let filter = gtk::FileFilter::new();
        filter.set_name(Some(&crate::i18n::tr("Font files")));
        for suffix in ["ttf", "otf", "ttc"] {
            filter.add_suffix(suffix);
        }
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&filter);
        let dialog = gtk::FileDialog::builder()
            .title(crate::i18n::tr("Add font file"))
            .modal(true)
            .filters(&filters)
            .default_filter(&filter)
            .build();
        let row = self.clone();
        dialog.open(window.as_ref(), gio::Cancellable::NONE, move |chosen| {
            if let Some(path) = chosen.ok().and_then(|file| file.path()) {
                row.add(path);
            }
        });
    }

    fn add(&self, source: PathBuf) {
        let root = self.root.as_ref().clone();
        let row = self.clone();
        crate::ui::theme::run_io(
            move || user_fonts::import(&root, &source),
            move |added| {
                match added {
                    Ok(font) => row.report(&rust_i18n::t!(
                        "Added %{family}. Restart SFE to use it.",
                        family = font.families.join(", ")
                    )),
                    Err(error) => row.report_failure(&error),
                }
                row.reload();
            },
        );
    }

    fn remove(&self, font: UserFont) {
        let root = self.root.as_ref().clone();
        let path = font.path.clone();
        let row = self.clone();
        crate::ui::theme::run_io(
            move || user_fonts::remove(&root, &path),
            move |removed| {
                match removed {
                    Ok(()) => row.after_removal(&font),
                    Err(error) => row.report_failure(&error),
                }
                row.reload();
            },
        );
    }

    /// A removed family stops loading at the next start, so the interface font falls
    /// back to the default unless another added file still provides it.
    fn after_removal(&self, removed: &UserFont) {
        let family = removed.families.join(", ");
        let chosen = self.preferences.interface_font();
        let still_provided = |family: &String| {
            self.fonts
                .borrow()
                .iter()
                .any(|font| font.path != removed.path && font.families.contains(family))
        };
        let lost = chosen
            .as_ref()
            .is_some_and(|chosen| removed.families.contains(chosen) && !still_provided(chosen));
        if lost {
            self.preferences.set_interface_font(None);
            self.report(&rust_i18n::t!(
                "Removed %{family}. The interface font is back to the default.",
                family = family
            ));
        } else {
            self.report(&rust_i18n::t!("Removed %{family}.", family = family));
        }
    }

    fn report(&self, text: &str) {
        self.status.remove_css_class("theme-editor-warning");
        self.status.set_text(text);
        self.status.set_visible(true);
    }

    fn report_failure(&self, error: &std::io::Error) {
        let detail = match error.kind() {
            std::io::ErrorKind::FileTooLarge => crate::i18n::tr("The font file is too large."),
            std::io::ErrorKind::InvalidData | std::io::ErrorKind::InvalidInput => {
                crate::i18n::tr("This file is not a font SFE can use.")
            }
            _ => crate::services::io_error_detail(error),
        };
        self.status.add_css_class("theme-editor-warning");
        self.status.set_text(&rust_i18n::t!(
            "Could not change the font files: %{error}",
            error = detail
        ));
        self.status.set_visible(true);
    }
}

#[cfg(test)]
mod tests;
