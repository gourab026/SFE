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
        paged::{PagedList, ROWS},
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
    let checks: Rc<Vec<_>> = Rc::new(files.iter().map(check_for).collect());
    let list = PagedList::new(ROWS, 4);
    let rows: Vec<gtk::Widget> = checks
        .iter()
        .map(|(check, _)| check.clone().upcast())
        .collect();
    list.show(&rows);
    layout.body.append(&chosen_count(&checks));
    list.append_to(&layout.body);
    list.keep_with(&layout.content);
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

/// Says how many files are ticked, since some are on other pages.
fn chosen_count(checks: &Rc<Vec<(gtk::CheckButton, Location)>>) -> gtk::Label {
    let label = crate::ui::controls::form_label("");
    let count = {
        let (label, checks) = (label.downgrade(), Rc::downgrade(checks));
        move || {
            let (Some(label), Some(checks)) = (label.upgrade(), checks.upgrade()) else {
                return;
            };
            let ticked = checks.iter().filter(|(check, _)| check.is_active()).count();
            label.set_text(&rust_i18n::replace_patterns(
                &crate::i18n::count("selected_of_items", checks.len()),
                &["selected"],
                &[crate::i18n::integer(ticked as u64)],
            ));
        }
    };
    count();
    for (check, _) in checks.iter() {
        let count = count.clone();
        check.connect_toggled(move |_| count());
    }
    label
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
