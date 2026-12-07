// SPDX-License-Identifier: MIT

//! The Custom CSS row: edit, import after confirmation, or remove the user stylesheet.

use std::rc::Rc;

use gtk::{gio, prelude::*};

use crate::ui::theme::ThemeManager;

#[derive(Clone)]
struct CssRow {
    themes: Rc<ThemeManager>,
    status: gtk::Label,
    confirm: gtk::Revealer,
    question: gtk::Label,
    preview: gtk::Label,
    pending: Rc<std::cell::RefCell<Option<String>>>,
}

pub(super) fn append_custom_css_option(content: &gtk::Box, themes: &Rc<ThemeManager>) {
    custom_css_row(content, themes);
}

fn custom_css_row(content: &gtk::Box, themes: &Rc<ThemeManager>) -> CssRow {
    let group = super::super::settings_group(content, "CUSTOM CSS");
    super::super::search::tag(&group, "Custom CSS");
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_valign(gtk::Align::Center);
    let edit = action_button("Edit CSS");
    let import = action_button("Import CSS");
    let remove = action_button("Remove");
    for button in [&edit, &import, &remove] {
        buttons.append(button);
    }
    group.append(&super::super::control_row(
        "Custom CSS",
        "Rules in ~/.config/sfe/style.css load after the theme and apply as soon as you save the file.",
        &buttons,
    ));
    let row = CssRow {
        themes: themes.clone(),
        status: status_label(),
        confirm: gtk::Revealer::new(),
        question: gtk::Label::new(None),
        preview: gtk::Label::new(None),
        pending: Rc::default(),
    };
    group.append(&confirm_panel(&row));
    group.append(&row.status);
    let state = row.clone();
    edit.connect_clicked(move |button| state.edit(button));
    let state = row.clone();
    import.connect_clicked(move |button| state.choose_import(button));
    let state = row.clone();
    remove.connect_clicked(move |_| state.remove());
    row
}

fn action_button(label: &str) -> gtk::Button {
    let button = gtk::Button::with_label(&crate::i18n::tr(label));
    button.add_css_class("settings-action-button");
    button
}

fn status_label() -> gtk::Label {
    let status = gtk::Label::new(None);
    status.add_css_class("theme-transfer-status");
    status.set_xalign(0.0);
    status.set_wrap(true);
    status.set_visible(false);
    status
}

fn confirm_panel(row: &CssRow) -> gtk::Revealer {
    let panel = gtk::Box::new(gtk::Orientation::Vertical, 10);
    panel.add_css_class("custom-css-confirm");
    row.question.set_xalign(0.0);
    row.question.set_wrap(true);
    row.preview.set_xalign(0.0);
    row.preview.set_yalign(0.0);
    row.preview.set_selectable(true);
    row.preview.add_css_class("custom-css-preview");
    let scroll = gtk::ScrolledWindow::builder()
        .child(&row.preview)
        .hscrollbar_policy(gtk::PolicyType::Automatic)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .min_content_height(80)
        .max_content_height(220)
        .propagate_natural_height(true)
        .build();
    panel.append(&row.question);
    panel.append(&scroll);
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    actions.set_halign(gtk::Align::End);
    let cancel = gtk::Button::with_label(&crate::i18n::tr("Cancel"));
    cancel.add_css_class("action-dialog-cancel");
    let apply = gtk::Button::with_label(&crate::i18n::tr("Apply"));
    apply.add_css_class("action-dialog-confirm");
    actions.append(&cancel);
    actions.append(&apply);
    panel.append(&actions);
    let state = row.clone();
    cancel.connect_clicked(move |_| state.close_confirm());
    let state = row.clone();
    apply.connect_clicked(move |_| state.apply());
    row.confirm.set_child(Some(&panel));
    row.confirm
        .set_transition_type(gtk::RevealerTransitionType::SlideDown);
    row.confirm.clone()
}

impl CssRow {
    fn edit(&self, button: &gtk::Button) {
        let window = button.root().and_downcast::<gtk::Window>();
        let status = self.status.clone();
        self.themes.user_stylesheet(move |opened| match opened {
            Ok(path) => {
                let file = gio::File::for_path(path);
                let status = status.clone();
                gtk::FileLauncher::new(Some(&file)).launch(
                    window.as_ref(),
                    gio::Cancellable::NONE,
                    move |launched| {
                        if let Err(error) = launched {
                            show_error(&status, &error.to_string());
                        }
                    },
                );
            }
            Err(error) => show_error(&status, &crate::services::io_error_detail(&error)),
        });
    }

    fn choose_import(&self, button: &gtk::Button) {
        let window = button.root().and_downcast::<gtk::Window>();
        let filter = gtk::FileFilter::new();
        filter.set_name(Some(&crate::i18n::tr("CSS files")));
        filter.add_suffix("css");
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&filter);
        let dialog = gtk::FileDialog::builder()
            .title(crate::i18n::tr("Import CSS"))
            .modal(true)
            .filters(&filters)
            .default_filter(&filter)
            .build();
        let row = self.clone();
        dialog.open(window.as_ref(), gio::Cancellable::NONE, move |chosen| {
            let Some(path) = chosen.ok().and_then(|file| file.path()) else {
                return;
            };
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let shown = row.clone();
            row.themes
                .read_stylesheet_import(path, move |read| match read {
                    Ok(css) => shown.ask(&name, css),
                    Err(error) => shown.show_failure(&error),
                });
        });
    }

    /// Shows the start of the chosen file and waits for Apply.
    fn ask(&self, name: &str, css: String) {
        self.question.set_text(&rust_i18n::t!(
            "Replace your custom CSS with “%{name}”? Your current file is kept as style.css.bak.",
            name = name
        ));
        self.preview.set_text(&css);
        self.pending.replace(Some(css));
        self.status.set_visible(false);
        self.confirm.set_reveal_child(true);
    }

    fn close_confirm(&self) {
        self.pending.take();
        self.confirm.set_reveal_child(false);
    }

    fn apply(&self) {
        let Some(css) = self.pending.take() else {
            return;
        };
        self.confirm.set_reveal_child(false);
        let row = self.clone();
        self.themes
            .replace_user_stylesheet(css, move |result| match result {
                Ok(()) => show_done(&row.status, &crate::i18n::tr("Custom CSS applied.")),
                Err(error) => row.show_failure(&error),
            });
    }

    fn remove(&self) {
        self.close_confirm();
        let row = self.clone();
        self.themes
            .remove_user_stylesheet(move |result| match result {
                Ok(()) => show_done(
                    &row.status,
                    &crate::i18n::tr("Custom CSS removed. A copy is kept as style.css.bak."),
                ),
                Err(error) => row.show_failure(&error),
            });
    }

    fn show_failure(&self, error: &std::io::Error) {
        let text = super::editor::catalog_message(error)
            .unwrap_or_else(|| crate::services::io_error_detail(error));
        show_error(&self.status, &text);
    }
}

fn show_done(status: &gtk::Label, text: &str) {
    status.remove_css_class("theme-editor-warning");
    status.set_text(text);
    status.set_visible(true);
}

fn show_error(status: &gtk::Label, detail: &str) {
    status.add_css_class("theme-editor-warning");
    status.set_text(&rust_i18n::t!(
        "Could not change the custom CSS: %{error}",
        error = detail
    ));
    status.set_visible(true);
}

#[cfg(test)]
mod tests;
