// SPDX-License-Identifier: MIT

//! What the project's Git automations suggest, and the fetch when it opens.

use std::{path::PathBuf, sync::atomic::AtomicBool};

use gtk::prelude::*;

use super::{
    Git,
    messages::{Message, Tone, name_some},
    notice::Run,
    work,
};
use crate::{
    assets::icons,
    i18n::tr,
    services::{
        git::{Branch, Checks, Look, Online},
        projects::GitAutomations,
    },
    ui::{
        controls::{ModalTone, message_dialog_layout},
        page_parts::label,
        paged::{PagedList, ROWS},
        projects::dialogs::present,
    },
};

#[derive(Default)]
struct Found {
    folders: Vec<PathBuf>,
    branches: Vec<Branch>,
}

impl Git {
    pub(in crate::ui::projects) fn set_habits(&self, habits: GitAutomations) {
        self.habits.replace(habits);
    }

    pub(super) fn checks(&self) -> Checks {
        let habits = self.habits.borrow();
        Checks {
            secrets: habits.find_secrets,
            largest: habits.largest(),
        }
    }

    /// Asks the servers once while the project is open, if the user turned that on.
    /// What goes wrong is not told, as nobody clicked anything.
    pub(in crate::ui::projects) fn opened(&self) {
        if self.was_opened.replace(true) || !self.habits.borrow().fetch {
            return;
        }
        for top in self.tops.borrow().iter() {
            let fetch = |changer: &crate::services::git::Changer| {
                changer.fetch(Online {
                    cancel: &AtomicBool::new(false),
                    progress: &|_| {},
                })
            };
            let (weak, place) = (self.weak.clone(), top.clone());
            work::run(top, fetch, move |_| {
                let git = weak.upgrade();
                if let Some(git) = git.filter(|git| git.top().as_ref() == Some(&place)) {
                    git.read();
                }
            });
        }
    }

    /// Looks for something to suggest, each thing once while the project is open.
    pub(super) fn look_for_suggestions(&self, look: &Look) {
        let habits = self.habits.borrow().clone();
        if look.unfinished.is_some() || !(habits.suggest_ignoring || habits.suggest_deleting) {
            return;
        }
        let files = look.files.clone();
        self.look_into(
            &self.suggesting,
            move |changer| {
                let mut found = Found::default();
                if habits.suggest_ignoring {
                    found.folders = changer.build_folders(&files);
                }
                if habits.suggest_deleting {
                    // Without an answer there is nothing to suggest.
                    found.branches = changer.merged_branches().unwrap_or_default();
                }
                Ok(found)
            },
            |git, found| git.suggest(found),
        );
    }

    fn suggest(&self, found: Found) {
        // What the user did last has the word.
        if self.notice.widget.get_visible() {
            return;
        }
        let Some(top) = self.top() else {
            return;
        };
        let mut suggested = self.suggested.borrow_mut();
        let mut is_new = |name: String| suggested.insert((top.clone(), name));
        let mut folders = found.folders;
        folders.retain(|folder| is_new(format!("folder {}", folder.display())));
        if !folders.is_empty() {
            self.suggest_ignoring(folders);
            return;
        }
        let mut branches = found.branches;
        branches.retain(|branch| is_new(format!("branch {}", branch.name)));
        if !branches.is_empty() {
            self.suggest_deleting(branches);
        }
    }

    fn suggest_ignoring(&self, folders: Vec<PathBuf>) {
        let names = folders.iter().map(|folder| folder.display().to_string());
        let title = rust_i18n::t!("Build output: %{names}", names = name_some(names));
        let message = Message {
            tone: Tone::Warning,
            title: title.into_owned(),
            text: tr("It can be made again, so it does not belong in a commit."),
        };
        let weak = self.weak.clone();
        let ignore: Run = Box::new(move || {
            let Some(git) = weak.upgrade() else {
                return;
            };
            let folders = folders.clone();
            git.act(
                move |changer| folders.iter().try_for_each(|folder| changer.ignore(folder)),
                |git, ()| git.notice.hide(),
            );
        });
        self.notice.show(&message, Some(("Ignore in Git", ignore)));
    }

    fn suggest_deleting(&self, branches: Vec<Branch>) {
        let names = branches.iter().map(|branch| branch.name.clone());
        let title = rust_i18n::t!("Already merged: %{names}", names = name_some(names));
        let message = Message {
            tone: Tone::Done,
            title: title.into_owned(),
            text: tr("The main branch has all of their commits."),
        };
        let weak = self.weak.clone();
        let review: Run = Box::new(move || {
            if let Some(git) = weak.upgrade() {
                confirm_deleting(&git, &branches);
            }
        });
        self.notice.show(&message, Some(("Delete…", review)));
    }
}

fn confirm_deleting(git: &Git, branches: &[Branch]) {
    let layout = message_dialog_layout(
        icons::TRASH,
        &tr("Delete merged branches?"),
        &tr("The main branch has all of their commits."),
        &tr("Delete branches"),
        ModalTone::Danger,
    );
    let rows = branches.iter().map(|branch| {
        let row = label(&branch.name, "git-dialog-row");
        row.upcast()
    });
    let list = PagedList::new(ROWS, 0);
    list.show(&rows.collect::<Vec<gtk::Widget>>());
    list.append_to(&layout.body);
    list.keep_with(&layout.body);
    let Some(close) = present(&git.widget, &layout) else {
        return;
    };
    let (git, branches) = (git.weak.clone(), branches.to_vec());
    layout.confirm.connect_clicked(move |_| {
        close();
        if let Some(git) = git.upgrade() {
            delete(&git, branches.clone());
        }
    });
}

fn delete(git: &Git, branches: Vec<Branch>) {
    let gone = branches.clone();
    git.act(
        move |changer| {
            let mut gone = gone.iter();
            gone.try_for_each(|branch| changer.delete_branch(&branch.name, &branch.id))
        },
        move |git, ()| {
            let names = name_some(branches.iter().map(|branch| branch.name.clone()));
            let title = rust_i18n::t!("Deleted “%{name}”", name = names);
            let message = Message {
                tone: Tone::Done,
                title: title.into_owned(),
                text: String::new(),
            };
            let weak = git.weak.clone();
            let back: Run = Box::new(move || {
                let Some(git) = weak.upgrade() else {
                    return;
                };
                let gone = branches.clone();
                git.act(
                    move |changer| {
                        let mut gone = gone.iter();
                        gone.try_for_each(|branch| changer.bring_back(&branch.name, &branch.id))
                    },
                    |git, ()| git.notice.hide(),
                );
            });
            git.notice.show(&message, Some(("Undo", back)));
        },
    );
}
