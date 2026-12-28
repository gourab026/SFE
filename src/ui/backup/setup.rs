// SPDX-License-Identifier: MIT

//! The dialog that chooses which folders a drive backs up.

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
};

use gtk::{glib, prelude::*};

use crate::{
    assets::icons,
    i18n::tr,
    ui::{
        controls::{ModalTone, form_check_button, message_dialog_layout},
        page_parts::link,
        paged::PagedList,
        projects::dialogs::{choose_folder, error_label, present, show_error},
        settings::abbreviate_home,
    },
};

const ROWS: usize = 8;

struct Choice {
    folder: PathBuf,
    chosen: bool,
}

struct Folders {
    drive: PathBuf,
    choices: RefCell<Vec<Choice>>,
    list: Rc<PagedList>,
}

/// `chosen` are the folders of the backup so far. `save` gets none to end it.
pub(super) fn show(
    anchor: &impl IsA<gtk::Widget>,
    (drive, name): (&Path, &str),
    chosen: Vec<PathBuf>,
    save: impl Fn(Vec<PathBuf>) + 'static,
) {
    let layout = message_dialog_layout(
        icons::HARD_DRIVE,
        &rust_i18n::t!("Back up to “%{drive}”", drive = name),
        &tr("SFE asks when you plug this drive in. Nothing you backed up is deleted."),
        &tr("Save"),
        ModalTone::Accent,
    );
    let is_new = chosen.is_empty();
    let folders = Rc::new(Folders {
        drive: drive.to_path_buf(),
        choices: RefCell::new(choices(chosen)),
        list: PagedList::new(ROWS, 6),
    });
    folders.list.append_to(&layout.body);
    folders.show();
    let add = link("Add folder…");
    layout.body.append(&add);
    let error = error_label(&layout.body);
    let Some(close) = present(anchor, &layout) else {
        return;
    };
    let (adding, refused) = (folders.clone(), error.clone());
    add.connect_clicked(move |button| {
        let (folders, error) = (adding.clone(), refused.clone());
        choose_folder(button, "Add folder", move |location| {
            let added = location.native_path().is_some_and(|path| folders.add(path));
            error.set_visible(false);
            if !added {
                show_error(
                    &error,
                    "Choose a folder on this computer, not on the drive.",
                );
            }
        });
    });
    layout.confirm.connect_clicked(move |_| {
        let chosen = folders.chosen();
        if chosen.is_empty() && is_new {
            show_error(&error, "Choose at least one folder.");
            return;
        }
        close();
        save(chosen);
    });
}

/// A first backup starts with the folders most people would miss.
fn choices(chosen: Vec<PathBuf>) -> Vec<Choice> {
    use glib::UserDirectory::{Desktop, Documents, Music, Pictures, Videos};
    let is_new = chosen.is_empty();
    let mut choices: Vec<Choice> = chosen
        .into_iter()
        .map(|folder| Choice {
            folder,
            chosen: true,
        })
        .collect();
    let home = glib::home_dir();
    for (folder, is_missed) in [
        (Documents, true),
        (Pictures, true),
        (Desktop, true),
        (Music, false),
        (Videos, false),
    ] {
        let Some(folder) = glib::user_special_dir(folder) else {
            continue;
        };
        let is_offered = choices.iter().any(|choice| choice.folder == folder);
        if folder != home && !is_offered && folder.is_dir() {
            choices.push(Choice {
                folder,
                chosen: is_new && is_missed,
            });
        }
    }
    choices
}

impl Folders {
    fn show(self: &Rc<Self>) {
        let rows: Vec<gtk::Widget> = self
            .choices
            .borrow()
            .iter()
            .enumerate()
            .map(|(index, choice)| self.row(index, choice))
            .collect();
        self.list.show(&rows);
    }

    fn row(self: &Rc<Self>, index: usize, choice: &Choice) -> gtk::Widget {
        let row = form_check_button(&abbreviate_home(&choice.folder));
        row.set_active(choice.chosen);
        let folders = Rc::downgrade(self);
        row.connect_toggled(move |row| {
            if let Some(folders) = folders.upgrade()
                && let Some(choice) = folders.choices.borrow_mut().get_mut(index)
            {
                choice.chosen = row.is_active();
            }
        });
        row.upcast()
    }

    /// `false` for a folder that can't be backed up to this drive.
    fn add(self: &Rc<Self>, folder: &Path) -> bool {
        let is_remote = crate::adapters::mount_watch::latest().is_remote_share(folder);
        if is_remote || folder.starts_with(&self.drive) || folder.to_str().is_none() {
            return false;
        }
        let index = {
            let mut choices = self.choices.borrow_mut();
            let known = choices.iter().position(|choice| choice.folder == folder);
            let index = known.unwrap_or(choices.len());
            if known.is_none() {
                choices.push(Choice {
                    folder: folder.to_path_buf(),
                    chosen: true,
                });
            }
            choices[index].chosen = true;
            index
        };
        self.show();
        self.list.go_to(index);
        true
    }

    fn chosen(&self) -> Vec<PathBuf> {
        let choices = self.choices.borrow();
        let chosen = choices.iter().filter(|choice| choice.chosen);
        chosen.map(|choice| choice.folder.clone()).collect()
    }
}
