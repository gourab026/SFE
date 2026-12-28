// SPDX-License-Identifier: MIT

//! Asks before a repository may run commands it brought along.

use gtk::{gio, glib, prelude::*};

use super::{
    Git,
    parts::{filling, label},
};
use crate::{
    assets::icons,
    i18n::tr,
    services::git::{Approvals, Brought, Programs},
    ui::{
        controls::{ModalTone, message_dialog_layout},
        paged::{PagedList, ROWS},
        projects::dialogs::{error_label, present, show_error},
    },
};

const NAME_WIDTH: i32 = 190;

pub(super) fn ask(git: &Git, programs: &Programs) {
    let layout = message_dialog_layout(
        icons::TERMINAL,
        &tr("Allow the commands and settings of this repository?"),
        &tr("SFE asks again if one of them changes."),
        &tr("Allow"),
        ModalTone::Accent,
    );
    let rows: Vec<gtk::Widget> = programs.items.iter().map(row).collect();
    let list = PagedList::new(ROWS, 0);
    list.show(&rows);
    list.append_to(&layout.body);
    list.keep_with(&layout.body);
    let error = error_label(&layout.body);
    let Some(close) = present(&git.widget, &layout) else {
        return;
    };
    let (git, programs) = (git.weak.clone(), programs.clone());
    layout.confirm.connect_clicked(move |_| {
        let (git, programs) = (git.clone(), programs.clone());
        let (error, close) = (error.clone(), close.clone());
        glib::spawn_future_local(async move {
            let allow = move || Approvals::default().allow(&programs);
            if !matches!(gio::spawn_blocking(allow).await, Ok(Ok(()))) {
                show_error(&error, "Your answer could not be saved");
                return;
            }
            close();
            if let Some(git) = git.upgrade() {
                git.read();
            }
        });
    });
}

fn row(brought: &Brought) -> gtk::Widget {
    let (name, command) = match brought {
        Brought::Setting { key, value } => (key.clone(), value.clone()),
        Brought::Hook(file) => {
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            (name.into_owned(), file.to_string_lossy().into_owned())
        }
    };
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    row.add_css_class("git-dialog-row");
    let name = label(&name, "");
    name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    name.set_width_request(NAME_WIDTH);
    name.set_max_width_chars(1);
    row.append(&name);
    let command = filling(&command, "git-quiet");
    command.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    row.append(&command);
    row.upcast()
}
