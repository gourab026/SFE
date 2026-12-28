// SPDX-License-Identifier: MIT

//! Asks before files are committed that people regret to publish.

use std::path::PathBuf;

use gtk::prelude::*;

use super::{
    Git,
    parts::{file_content, label},
};
use crate::{
    assets::icons,
    i18n::{self, tr},
    services::git::{Change, Risk},
    ui::{
        browser::format_file_size,
        controls::{ModalTone, message_dialog_layout},
        paged::{PagedList, ROWS},
        projects::dialogs::present,
    },
};

/// GitHub takes no file with more bytes than this.
const REFUSED: u64 = 100 * 1024 * 1024;

pub(super) fn ask(git: &Git, risks: &[(PathBuf, Risk)]) {
    let files = i18n::count("files", risks.len());
    let title = rust_i18n::t!("Check %{files} before you commit", files = files);
    let is_large = |(_, risk): &(PathBuf, Risk)| matches!(risk, Risk::Large(_));
    let text = tr(if risks.iter().all(is_large) {
        "Large files stay in the history and make every copy of the repository bigger."
    } else {
        "What you push can stay readable for others, even if you delete it later."
    });
    let layout = message_dialog_layout(
        icons::SCAN_ATTENTION,
        &title,
        &text,
        &tr("Commit anyway"),
        ModalTone::Danger,
    );
    let rows = risks.iter().map(|(path, risk)| {
        let row = file_content(Some(Change::New), path, None);
        row.append(&label(&reason(*risk), "git-warned"));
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
            git.commit.commit_anyway(&git);
        }
    });
}

fn reason(risk: Risk) -> String {
    match risk {
        Risk::Name => tr("Often holds passwords or keys"),
        Risk::PrivateKey => tr("Private key"),
        Risk::Token => tr("Access key"),
        Risk::Large(size) if size > REFUSED => {
            let size = format_file_size(size);
            rust_i18n::t!("%{size}, too large for GitHub", size = size).into_owned()
        }
        Risk::Large(size) => format_file_size(size),
    }
}
