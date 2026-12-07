// SPDX-License-Identifier: MIT

//! Import and Export buttons for theme files.

use std::{io, path::PathBuf, rc::Rc};

use gtk::{gio, prelude::*};

use crate::{assets::icons, ui::theme::ThemeManager};

pub(super) struct TransferActions {
    pub(super) import: gtk::Button,
    pub(super) export: gtk::Button,
    pub(super) status: gtk::Label,
}

pub(super) fn transfer_actions(themes: &Rc<ThemeManager>) -> TransferActions {
    let import = super::library_button(icons::DOWNLOADS, "Import theme");
    let export = super::library_button(icons::FILE_CODE, "Export theme");
    let status = gtk::Label::new(None);
    status.add_css_class("theme-transfer-status");
    status.set_xalign(0.0);
    status.set_wrap(true);
    status.set_visible(false);
    let (manager, shown) = (themes.clone(), status.clone());
    import.connect_clicked(move |button| choose_import(button, &manager, &shown));
    let (manager, shown) = (themes.clone(), status.clone());
    export.connect_clicked(move |button| choose_export(button, &manager, &shown));
    TransferActions {
        import,
        export,
        status,
    }
}

fn theme_file_dialog(title: &str) -> gtk::FileDialog {
    let filter = gtk::FileFilter::new();
    filter.set_name(Some(&crate::i18n::tr("Theme files")));
    filter.add_suffix("toml");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    gtk::FileDialog::builder()
        .title(crate::i18n::tr(title))
        .modal(true)
        .filters(&filters)
        .default_filter(&filter)
        .build()
}

fn choose_import(button: &gtk::Button, themes: &Rc<ThemeManager>, status: &gtk::Label) {
    let window = button.root().and_downcast::<gtk::Window>();
    let (themes, status) = (themes.clone(), status.clone());
    theme_file_dialog("Import theme").open(
        window.as_ref(),
        gio::Cancellable::NONE,
        move |chosen| {
            let Some(path) = chosen.ok().and_then(|file| file.path()) else {
                return;
            };
            themes.import_theme(path, move |result| {
                show(
                    &status,
                    result.map(|_| crate::i18n::tr("Theme imported.")),
                    |error| {
                        rust_i18n::t!("Could not import the theme: %{error}", error = error)
                            .into_owned()
                    },
                );
            });
        },
    );
}

fn choose_export(button: &gtk::Button, themes: &Rc<ThemeManager>, status: &gtk::Label) {
    let window = button.root().and_downcast::<gtk::Window>();
    let dialog = theme_file_dialog("Export theme");
    dialog.set_initial_name(Some(&export_file_name(&themes.appearance_tokens().name)));
    let (themes, status) = (themes.clone(), status.clone());
    dialog.save(window.as_ref(), gio::Cancellable::NONE, move |chosen| {
        let Some(path) = chosen.ok().and_then(|file| file.path()) else {
            return;
        };
        export_to(&themes, path, &status);
    });
}

fn export_to(themes: &ThemeManager, path: PathBuf, status: &gtk::Label) {
    let status = status.clone();
    themes.export_theme(path, move |result| {
        show(
            &status,
            result.map(|()| crate::i18n::tr("Theme exported.")),
            |error| {
                rust_i18n::t!("Could not export the theme: %{error}", error = error).into_owned()
            },
        );
    });
}

fn show(status: &gtk::Label, result: io::Result<String>, failed: impl FnOnce(String) -> String) {
    let (text, error) = match result {
        Ok(text) => (text, false),
        Err(error) => (
            super::editor::catalog_message(&error)
                .unwrap_or_else(|| failed(crate::services::io_error_detail(&error))),
            true,
        ),
    };
    status.set_text(&text);
    if error {
        status.add_css_class("theme-editor-warning");
    } else {
        status.remove_css_class("theme-editor-warning");
    }
    status.set_visible(true);
}

/// A file name built from the theme's name, keeping only characters safe in any folder.
pub(super) fn export_file_name(theme_name: &str) -> String {
    let stem: String = theme_name
        .to_lowercase()
        .chars()
        .map(|character| {
            if character.is_alphanumeric() {
                character
            } else {
                '-'
            }
        })
        .collect();
    let stem = stem
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    if stem.is_empty() {
        "theme.toml".to_owned()
    } else {
        format!("{stem}.toml")
    }
}

#[cfg(test)]
mod tests;
