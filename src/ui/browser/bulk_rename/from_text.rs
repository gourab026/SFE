// SPDX-License-Identifier: MIT

//! The tick that names pictures by the text in them. Nothing is renamed before Rename.

use std::{cell::Cell, path::PathBuf, rc::Rc};

use gtk::{gio, glib, prelude::*};

use super::Form;
use crate::{
    app::bulk_rename::names_from_text,
    i18n::tr,
    model::FileEntry,
    services::text_recognition,
    ui::{browser::text_recognition::is_picture, controls::form_check_button, paged::text_row},
};

pub(super) fn append(body: &gtk::Box, form: &Rc<Form>, entries: &[FileEntry]) {
    if !entries.iter().any(is_picture) {
        return;
    }
    let check = form_check_button(&tr("Name pictures by the text in them"));
    let hint = gtk::Label::builder()
        .xalign(0.0)
        .wrap(true)
        .visible(false)
        .build();
    hint.add_css_class("project-hint");
    body.insert_child_after(&check, Some(&form.number));
    if !text_recognition::is_installed(&text_recognition::directory()) {
        check.set_sensitive(false);
        let missing = text_row(&tr(
            "The text recognition models are not downloaded. Download them in Settings → General → Optional features.",
        ));
        body.insert_child_after(&missing, Some(&check));
        return;
    }
    body.insert_child_after(&hint, Some(&check));
    let pictures: Rc<Vec<Option<PathBuf>>> = Rc::new(
        entries
            .iter()
            .map(|entry| {
                let path = is_picture(entry).then(|| entry.location.native_path())?;
                path.map(|path| path.to_path_buf())
            })
            .collect(),
    );
    // Reading goes on after the tick is removed, so ticking it again starts nothing twice.
    let reading = Rc::new(Cell::new(false));
    let weak = Rc::downgrade(form);
    check.connect_toggled(move |check| {
        let Some(form) = weak.upgrade() else {
            return;
        };
        form.uses_text.set(check.is_active());
        form.refresh();
        if check.is_active() && !reading.replace(true) {
            read_all(&form, pictures.clone(), hint.clone());
        }
    });
}

fn read_all(form: &Rc<Form>, pictures: Rc<Vec<Option<PathBuf>>>, hint: gtk::Label) {
    let weak = Rc::downgrade(form);
    let total = pictures.iter().flatten().count();
    glib::spawn_future_local(async move {
        let mut done = 0;
        for (index, picture) in pictures.iter().enumerate() {
            let Some(picture) = picture.clone() else {
                continue;
            };
            done += 1;
            hint.set_visible(true);
            hint.set_text(&rust_i18n::t!(
                "Reading picture %{done} of %{total}…",
                done = done,
                total = total
            ));
            let models = text_recognition::directory();
            let text = gio::spawn_blocking(move || text_recognition::recognize(&models, &picture));
            let text = text.await.ok().and_then(Result::ok);
            // The dialog was closed.
            let Some(form) = weak.upgrade() else {
                return;
            };
            if let Some(slot) = form.texts.borrow_mut().get_mut(index) {
                *slot = text;
            }
            form.refresh();
        }
        hint.set_text(&tr("Check the names: recognition can misread characters."));
    });
}

impl Form {
    /// The names the rule starts from.
    pub(super) fn bases(&self, folder: &std::collections::HashSet<String>) -> Vec<String> {
        if self.uses_text.get() {
            names_from_text(&self.names, &self.texts.borrow(), folder)
        } else {
            self.names.clone()
        }
    }
}
