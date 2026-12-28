// SPDX-License-Identifier: MIT

//! What's using this?: the programs that have an item open.

use std::path::{Path, PathBuf};

use gtk::{gio, glib, prelude::*};

use super::ViewState;
use crate::{
    adapters::{ProgramUse, programs_using},
    i18n::tr,
    model::Location,
    ui::{
        controls::{ModalTone, message_dialog_layout},
        paged::{PagedList, text_row},
        projects::dialogs::present,
    },
};

const ROWS: usize = 8;

impl ViewState {
    pub(super) fn show_programs_using(&self, path: PathBuf) {
        let layout = message_dialog_layout(
            crate::assets::icons::APP_WINDOW,
            &tr("What's using this?"),
            &super::paths::compact_display_path(&Location::local(path.clone())),
            &tr("Close"),
            ModalTone::Accent,
        );
        layout.content.add_css_class("duplicates-dialog");
        layout.cancel.set_visible(false);
        layout.body.add_css_class("duplicates-body");
        let list = PagedList::new(ROWS, 6);
        list.say(&tr("Looking for programs…"));
        list.append_to(&layout.body);
        layout.body.append(&text_row(&tr(
            "Programs of other users and of the system can't be named.",
        )));
        list.clone().keep_with(&layout.body);
        let Some(close) = present(&self.overlay, &layout) else {
            return;
        };
        layout.confirm.connect_clicked(move |_| close());
        glib::spawn_future_local(async move {
            let looked_in = path.clone();
            let programs = gio::spawn_blocking(move || programs_using(&looked_in)).await;
            let programs = programs.unwrap_or_default();
            if programs.is_empty() {
                list.say(&tr("None of your programs has it open."));
            } else {
                let rows: Vec<_> = programs.iter().map(|used| row(used, &path)).collect();
                list.show(&rows);
            }
        });
    }
}

fn row(program: &ProgramUse, root: &Path) -> gtk::Widget {
    let name = gtk::Label::builder()
        .label(&program.name)
        .xalign(0.0)
        .build();
    name.add_css_class("duplicates-status");
    let mut shown: Vec<String> = program
        .files
        .iter()
        .filter_map(|file| file.strip_prefix(root).ok())
        .filter(|file| !file.as_os_str().is_empty())
        .map(|file| file.display().to_string())
        .collect();
    if program.more_files > 0 {
        shown.push(crate::i18n::count("more_items", program.more_files));
    }
    let row = gtk::Box::new(gtk::Orientation::Vertical, 0);
    row.append(&name);
    if !shown.is_empty() {
        let files = gtk::Label::builder()
            .label(shown.join(", "))
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::Middle)
            .build();
        files.add_css_class("duplicates-note");
        row.append(&files);
    }
    row.upcast()
}
