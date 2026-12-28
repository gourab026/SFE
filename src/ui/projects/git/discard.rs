// SPDX-License-Identifier: MIT

//! Asks before changes are thrown away.

use std::{io, path::Path};

use gtk::{gio, prelude::*};

use super::{
    Git,
    parts::{change_of, file_content},
};
use crate::{
    assets::icons,
    i18n::tr,
    services::git::ChangedFile,
    ui::{
        controls::{ModalTone, message_dialog_layout},
        paged::{PagedList, ROWS},
        projects::dialogs::present,
    },
};

pub(super) fn ask(git: &Git, files: Vec<ChangedFile>) {
    let Some(look) = git.seen().filter(|_| !files.is_empty()) else {
        return;
    };
    let title = rust_i18n::t!(
        "Discard changes in %{files}?",
        files = crate::i18n::count("files", files.len())
    );
    let layout = message_dialog_layout(
        icons::TRASH,
        &title,
        &tr("Your edited copies go to the Trash first."),
        &tr("Discard changes"),
        ModalTone::Danger,
    );
    let rows = files.iter().map(|file| {
        let count = look.counts.get(&file.path).copied();
        let row = file_content(change_of(file), &file.path, count);
        row.add_css_class("git-dialog-row");
        row.upcast()
    });
    let list = PagedList::new(ROWS, 0);
    list.show(&rows.collect::<Vec<gtk::Widget>>());
    list.append_to(&layout.body);
    list.keep_with(&layout.body);
    let Some(close) = present(&git.widget, &layout) else {
        return;
    };
    let git = git.weak.clone();
    layout.confirm.connect_clicked(move |_| {
        close();
        if let Some(git) = git.upgrade() {
            let files = files.clone();
            git.act(move |changer| changer.discard(&files, to_trash), |_, ()| {});
        }
    });
}

pub(super) fn to_trash(path: &Path) -> io::Result<()> {
    gio::File::for_path(path)
        .trash(gio::Cancellable::NONE)
        .map_err(io::Error::other)
}
