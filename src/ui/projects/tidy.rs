// SPDX-License-Identifier: MIT

//! Shows the files a folder rule would move and moves the ticked ones, as an
//! ordinary move that Undo reverts.

use std::rc::Rc;

use gtk::prelude::*;

use super::dialogs::{error_label, present, show_error};
use crate::{
    assets::icons,
    i18n::tr,
    model::Location,
    services::{
        PasteItem, TransferConflict,
        projects::{Rule, WaitingFile},
    },
    ui::{
        browser::{BrowserView, format_file_size},
        controls::{form_check_button, modal_layout},
        settings::abbreviate_home,
    },
};

pub(super) fn show(view: &BrowserView, rule: &Rule, files: &[WaitingFile]) {
    let Some(destination) = rule.destination() else {
        return;
    };
    let layout = modal_layout(
        icons::FOLDER_INPUT,
        &tr("Files waiting to move"),
        &rust_i18n::t!(
            "They go to %{folder}",
            folder = abbreviate_home(&destination)
        ),
        &tr("Move"),
    );
    layout.content.add_css_class("wide");
    let list = gtk::Box::new(gtk::Orientation::Vertical, 4);
    let checks: Rc<Vec<_>> = Rc::new(files.iter().map(check_for).collect());
    for (check, _) in checks.iter() {
        list.append(check);
    }
    let scroll = gtk::ScrolledWindow::builder()
        .child(&list)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .max_content_height(320)
        .build();
    layout.body.append(&scroll);
    let note = crate::ui::controls::form_label(&tr(
        "Undo puts them back. A file with the same name is kept beside the new one.",
    ));
    note.set_wrap(true);
    layout.body.append(&note);
    let error = error_label(&layout.body);
    let Some(close) = present(&view.overlay(), &layout) else {
        return;
    };
    let view = view.downgrade();
    layout.confirm.connect_clicked(move |_| {
        let Some(view) = view.upgrade() else {
            return;
        };
        let chosen: Vec<_> = checks
            .iter()
            .filter(|(check, _)| check.is_active())
            .map(|(_, location)| location.clone())
            .collect();
        match move_files(&view, &destination, chosen) {
            Ok(()) => close(),
            Err(message) => show_error(&error, message),
        }
    });
}

fn check_for(file: &WaitingFile) -> (gtk::CheckButton, Location) {
    let name = file.path.file_name().unwrap_or_default().to_string_lossy();
    let check = form_check_button(&format!("{name}  {}", format_file_size(file.size)));
    check.set_active(true);
    (check, Location::local(&file.path))
}

fn move_files(
    view: &BrowserView,
    destination: &std::path::Path,
    files: Vec<Location>,
) -> Result<(), &'static str> {
    if files.is_empty() {
        return Err("Tick at least one file");
    }
    let browser = view.browser();
    if !browser.can_start_operation() || browser.has_foreground_operation() {
        return Err("Wait for the current file operation to finish");
    }
    let items = files
        .into_iter()
        .map(|source| PasteItem {
            source,
            conflict: TransferConflict::KeepBoth,
            target_name: None,
        })
        .collect();
    browser.transfer(Location::local(destination), items, true, false);
    Ok(())
}
