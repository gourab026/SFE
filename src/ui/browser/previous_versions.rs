// SPDX-License-Identifier: MIT

//! Previous Versions: an item's earlier states in the snapshots of its drive.

use std::{path::Path, rc::Rc};

use gtk::{gio, glib, prelude::*};

use super::ViewState;
use crate::{
    i18n::tr,
    model::{FileEntry, Location},
    services::{
        PasteItem, TransferConflict,
        snapshots::{self, Found, Version},
    },
    ui::{
        browser::entry::format_file_size,
        controls::{ModalTone, message_dialog_layout},
        modified_date::set_full_modified_date,
        page_parts::link,
        paged::PagedList,
        projects::dialogs::{Close, present},
    },
};

const ROWS: usize = 8;

#[derive(Clone, Copy)]
enum Wish {
    Open,
    Compare,
    CopyBack,
}

pub(super) fn is_offered(entry: &FileEntry) -> bool {
    entry.location.native_path().is_some_and(|path| {
        !crate::adapters::mount_watch::latest().is_remote_share(path)
            && snapshots::may_have_versions(path)
    })
}

impl ViewState {
    pub(super) fn show_previous_versions(self: &Rc<Self>, entry: FileEntry) {
        let Some(path) = entry.location.native_path().map(Path::to_path_buf) else {
            return;
        };
        let layout = message_dialog_layout(
            crate::assets::icons::CLOCK,
            &tr("Previous Versions"),
            &entry.display_name,
            &tr("Close"),
            ModalTone::Accent,
        );
        layout.content.add_css_class("duplicates-dialog");
        layout.cancel.set_visible(false);
        layout.body.add_css_class("duplicates-body");
        let list = PagedList::new(ROWS, 6);
        list.say(&tr("Looking through the snapshots…"));
        list.append_to(&layout.body);
        list.clone().keep_with(&layout.body);
        let Some(close) = present(&self.overlay, &layout) else {
            return;
        };
        let closing = close.clone();
        layout.confirm.connect_clicked(move |_| closing());
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let found = gio::spawn_blocking(move || snapshots::versions_of(&path)).await;
            let (Ok(found), Some(state)) = (found, weak.upgrade()) else {
                return;
            };
            if found.versions.is_empty() {
                list.say(&tr(nothing_found(&found)));
                return;
            }
            let rows: Vec<gtk::Widget> = found
                .versions
                .into_iter()
                .map(|version| state.version_row(&entry, version, &close).upcast())
                .collect();
            list.show(&rows);
        });
    }

    fn version_row(
        self: &Rc<Self>,
        entry: &FileEntry,
        version: Version,
        close: &Close,
    ) -> gtk::Box {
        let date = gtk::Label::builder().xalign(0.0).build();
        date.add_css_class("duplicates-status");
        set_full_modified_date(&date, Some(version.modified));
        let snapshot = rust_i18n::t!(
            "Snapshot %{name}",
            name = version.snapshot.to_string_lossy()
        );
        let detail = if version.is_folder {
            snapshot.into_owned()
        } else {
            format!("{snapshot} · {}", format_file_size(version.size))
        };
        let detail = gtk::Label::builder()
            .label(detail)
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::Middle)
            .build();
        detail.add_css_class("duplicates-note");
        let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
        words.set_hexpand(true);
        words.append(&date);
        words.append(&detail);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        row.append(&words);
        let wishes = [
            ("Open", Wish::Open),
            ("Compare", Wish::Compare),
            ("Copy back", Wish::CopyBack),
        ];
        let version = Rc::new(version);
        for (name, wish) in wishes {
            let button = link(name);
            let (weak, close) = (Rc::downgrade(self), close.clone());
            let (entry, version) = (entry.clone(), version.clone());
            button.connect_clicked(move |_| {
                close();
                if let Some(state) = weak.upgrade() {
                    state.use_version(&entry, &version, wish);
                }
            });
            row.append(&button);
        }
        row
    }

    fn use_version(self: &Rc<Self>, entry: &FileEntry, version: &Version, wish: Wish) {
        let location = Location::local(version.path.clone());
        match (wish, version.is_folder) {
            (Wish::Open, true) => self.browser.navigate_location(location, true),
            (Wish::Open, false) => {
                super::desktop::open_location(&location, &self.overlay, &self.browser);
            }
            (Wish::Compare, true) => {
                if let Some(now) = entry.location.native_path() {
                    self.show_folder_comparison([version.path.clone(), now.to_path_buf()]);
                }
            }
            (Wish::Compare, false) => {
                let before = FileEntry {
                    location,
                    display_name: format!(
                        "{} ({})",
                        entry.display_name,
                        version.snapshot.to_string_lossy()
                    ),
                    ..entry.clone()
                };
                self.show_comparison(&[before, entry.clone()]);
            }
            (Wish::CopyBack, _) => {
                let Some(folder) = entry.location.parent() else {
                    return;
                };
                let item = PasteItem {
                    source: location,
                    conflict: TransferConflict::KeepBoth,
                    target_name: None,
                };
                self.browser.transfer(folder, vec![item], false, true);
            }
        }
    }
}

fn nothing_found(found: &Found) -> &'static str {
    if found.denied {
        "This system lets only the administrator read its snapshots."
    } else {
        "The snapshots hold no other version of it."
    }
}
