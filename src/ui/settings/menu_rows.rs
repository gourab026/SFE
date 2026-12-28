// SPDX-License-Identifier: MIT

//! Which rows the right-click menus show.

use std::rc::Rc;

use gtk::prelude::*;

use crate::{
    i18n::tr,
    ui::{
        controls::form_check_button,
        menu_rows::{CHOOSABLE, RowName},
        page_parts::link,
        paged::PagedList,
        preferences::PreferenceManager,
    },
};

const ROWS: usize = 8;

pub(super) fn append(content: &gtk::Box, manager: &Rc<PreferenceManager>) {
    let control = gtk::Box::new(gtk::Orientation::Vertical, 8);
    control.set_hexpand(true);
    let list = PagedList::new(ROWS, 6);
    let rows: Vec<gtk::Widget> = CHOOSABLE
        .into_iter()
        .map(|name| row(name, manager).upcast())
        .collect();
    list.show(&rows);
    list.append_to(&control);
    list.keep_with(&control);
    let reset = link("Show all rows");
    manager.bind_preference(
        &reset,
        |manager| !manager.hidden_menu_rows().is_empty(),
        |reset, any_hidden| reset.set_sensitive(any_hidden),
    );
    let weak = Rc::downgrade(manager);
    reset.connect_clicked(move |_| {
        if let Some(manager) = weak.upgrade() {
            manager.set_hidden_menu_rows(Vec::new());
        }
    });
    control.append(&reset);
    let row = super::control_row(
        "Right-click menu",
        "Untick what you never use. Open and Move to Trash always stay, and shortcuts keep working.",
        &control,
    );
    // Beside a list this tall, a centred title is far from its first row.
    if let Some(copy) = row.first_child() {
        copy.set_valign(gtk::Align::Start);
    }
    content.append(&row);
}

fn row(name: RowName, manager: &Rc<PreferenceManager>) -> gtk::CheckButton {
    let check = form_check_button(tr(name).trim_end_matches('…'));
    manager.bind_preference(
        &check,
        move |manager| !manager.hidden_menu_rows().iter().any(|row| row == name),
        |check, shown| {
            if let Some(check) = check.downcast_ref::<gtk::CheckButton>()
                && check.is_active() != shown
            {
                check.set_active(shown);
            }
        },
    );
    let weak = Rc::downgrade(manager);
    check.connect_toggled(move |check| {
        let Some(manager) = weak.upgrade() else {
            return;
        };
        let mut hidden = manager.hidden_menu_rows();
        let was_shown = !hidden.iter().any(|row| row == name);
        if was_shown == check.is_active() {
            return;
        }
        hidden.retain(|row| row != name);
        if !check.is_active() {
            hidden.push(name.to_owned());
        }
        manager.set_hidden_menu_rows(hidden);
    });
    check
}
