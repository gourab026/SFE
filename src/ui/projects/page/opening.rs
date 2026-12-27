// SPDX-License-Identifier: MIT

//! What opening the project brings up besides its ticked items.

use std::rc::Rc;

use gtk::prelude::*;

use super::{Page, hint, on_click, text_button};
use crate::{
    i18n::tr,
    services::projects::Project,
    ui::{controls::form_check_button, page_parts::clear, settings::WrapRow, tabs_session},
};

pub(super) fn show(page: &Rc<Page>, project: &Project) {
    let content = &page.opening;
    clear(content);
    content.append(&hint(&summary(project)));
    content.append(&terminal_check(page, project));
    let buttons = WrapRow::new(8);
    let save = text_button("Save open tabs");
    on_click(&save, &Rc::downgrade(page), |page, _| {
        page.window_action("save-project-tabs");
    });
    buttons.append(&save);
    if project.tabs.is_some() {
        let forget = text_button("Forget saved tabs");
        on_click(&forget, &Rc::downgrade(page), |page, _| {
            page.edit(|project| project.tabs = None);
        });
        buttons.append(&forget);
    }
    content.append(&buttons);
}

/// What the button that opens the project brings up.
pub(super) fn summary(project: &Project) -> String {
    if let Some(session) = project.tabs.as_deref().and_then(tabs_session::parse) {
        return crate::i18n::count("saved_tabs", session.tabs.len());
    }
    tr(if project.folders().is_empty() {
        "Opens this page in a new window"
    } else {
        "Opens its folders as tabs in a new window"
    })
}

fn terminal_check(page: &Rc<Page>, project: &Project) -> gtk::CheckButton {
    let check = form_check_button(&tr("Open a terminal in the first folder"));
    check.set_active(project.terminal);
    check.set_sensitive(!project.folders().is_empty());
    let page = Rc::downgrade(page);
    check.connect_toggled(move |check| {
        if let Some(page) = page.upgrade() {
            let terminal = check.is_active();
            page.edit_in_place(move |project| project.terminal = terminal);
        }
    });
    check
}
