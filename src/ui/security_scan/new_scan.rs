// SPDX-License-Identifier: MIT

//! The dialog that chooses what to scan.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gtk::{gio, glib, prelude::*};

use super::{
    ask,
    repositories::{self, Repository},
    scans_left, standing,
    trouble::Trouble,
    watch, widgets,
    work::{self, Known},
};
use crate::{
    assets::icons,
    i18n::{self, tr},
    model::ScanPage,
    services::{
        git::{self, Commit},
        sentrint::{Pushed, Scan},
    },
    ui::{
        accessibility,
        browser::{BrowserView, WeakBrowserView},
        controls::{ModalLayout, form_error_label, form_label, modal_layout},
        latest::Latest,
        projects::{self, Close, present_dialog},
    },
    util::{DateDisplay, modified_date_for_seconds},
};

const MOST_BRANCHES: usize = 50;
const MOST_COMMITS: usize = 50;
/// Longer names and subjects would push the dialog out of the window.
const LONGEST_ENTRY: usize = 60;

struct Dialog {
    project: String,
    view: WeakBrowserView,
    folder: gtk::DropDown,
    branch: gtk::DropDown,
    commit: gtk::DropDown,
    note: gtk::Label,
    again: gtk::Button,
    error: gtk::Label,
    confirm: gtk::Button,
    close: RefCell<Option<Close>>,
    repositories: RefCell<Vec<Repository>>,
    branches: RefCell<Vec<String>>,
    commits: RefCell<Vec<Commit>>,
    /// What the service said about the chosen repository.
    known: RefCell<Option<Result<Known, Trouble>>>,
    /// The user wants a commit scanned again.
    force: Cell<bool>,
    /// The lists are being filled, so a change of the selection is not the user's.
    filling: Cell<bool>,
    nothing_pushed: Cell<bool>,
    question: Cell<u64>,
    reading: Latest,
}

/// What the dialog's main button does.
#[derive(Clone, Debug, Eq, PartialEq)]
enum Offer {
    /// Something is still missing.
    Wait,
    Scan {
        left: u32,
    },
    NoneLeft,
    /// The commit was scanned before.
    Show(Scan),
}

pub(super) fn show(view: &BrowserView, project: &str) {
    if standing(project).is_none_or(|standing| standing.step.is_some()) {
        return;
    }
    let layout = modal_layout(
        icons::SEARCH,
        &tr("New scan"),
        &tr("Checks what you have pushed to GitHub."),
        &tr("Scan"),
    );
    let dialog = Dialog::new(view, project, &layout);
    let Some(close) = present_dialog(&view.overlay(), &layout) else {
        return;
    };
    dialog.close.replace(Some(close));
    dialog.follow(&layout);
    dialog.update();
    dialog.load_repositories();
}

fn dropdown(body: &gtk::Box, name: &str) -> gtk::DropDown {
    let label = form_label(&tr(name));
    let choice = gtk::DropDown::from_strings(&[]);
    choice.add_css_class("form-control");
    choice.set_sensitive(false);
    accessibility::set_labelled_by(&choice, &[label.upcast_ref()]);
    body.append(&label);
    body.append(&choice);
    choice
}

impl Dialog {
    fn new(view: &BrowserView, project: &str, layout: &ModalLayout) -> Rc<Self> {
        let folder = dropdown(&layout.body, "Folder");
        layout.body.append(&widgets::text(
            &tr("Its whole repository is scanned. You can filter the results by folder."),
            "security-detail",
        ));
        let branch = dropdown(&layout.body, "Branch");
        let commit = dropdown(&layout.body, "Commit");
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let note = widgets::text("", "security-detail");
        let again = widgets::link("Scan again");
        row.append(&note);
        row.append(&again);
        layout.body.append(&row);
        let error = form_error_label();
        error.set_wrap(true);
        layout.body.append(&error);
        Rc::new(Self {
            project: project.to_owned(),
            view: view.downgrade(),
            folder,
            branch,
            commit,
            note,
            again,
            error,
            confirm: layout.confirm.clone(),
            close: RefCell::default(),
            repositories: RefCell::default(),
            branches: RefCell::default(),
            commits: RefCell::default(),
            known: RefCell::default(),
            force: Cell::default(),
            filling: Cell::default(),
            nothing_pushed: Cell::default(),
            question: Cell::default(),
            reading: Latest::default(),
        })
    }

    /// The dialog's content keeps this state; everything inside refers back weakly.
    fn follow(self: &Rc<Self>, layout: &ModalLayout) {
        self.on_choice(&self.folder, |dialog| {
            dialog.load_branches();
            dialog.ask_service();
        });
        self.on_choice(&self.branch, Self::load_commits);
        self.on_choice(&self.commit, |dialog| dialog.update());
        let weak = Rc::downgrade(self);
        self.again.connect_clicked(move |_| {
            if let Some(dialog) = weak.upgrade() {
                dialog.force.set(true);
                dialog.update();
                dialog.confirm.grab_focus();
            }
        });
        let weak = Rc::downgrade(self);
        self.confirm.connect_clicked(move |_| {
            if let Some(dialog) = weak.upgrade() {
                dialog.submit();
            }
        });
        let state = RefCell::new(Some(self.clone()));
        layout.content.connect_destroy(move |_| {
            state.borrow_mut().take();
        });
    }

    fn on_choice(self: &Rc<Self>, choice: &gtk::DropDown, run: impl Fn(&Rc<Self>) + 'static) {
        let weak = Rc::downgrade(self);
        choice.connect_selected_notify(move |_| {
            if let Some(dialog) = weak.upgrade().filter(|dialog| !dialog.filling.get()) {
                dialog.force.set(false);
                run(&dialog);
            }
        });
    }

    fn fill(&self, choice: &gtk::DropDown, entries: &[String]) {
        let entries: Vec<String> = entries.iter().map(|entry| shortened(entry)).collect();
        let entries: Vec<&str> = entries.iter().map(String::as_str).collect();
        self.filling.set(true);
        choice.set_model(Some(&gtk::StringList::new(&entries)));
        choice.set_selected(0);
        choice.set_sensitive(entries.len() > 1);
        self.filling.set(false);
    }

    fn load_repositories(self: &Rc<Self>) {
        let Some(project) = projects::find(&self.project) else {
            return;
        };
        let folders = repositories::local_folders(&project);
        let cancel = self.reading.start();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let found = gio::spawn_blocking(move || repositories::find(&folders, &cancel)).await;
            if let (Some(dialog), Ok(Some(found))) = (weak.upgrade(), found) {
                let names: Vec<String> = found.iter().map(Repository::name).collect();
                dialog.repositories.replace(found);
                dialog.fill(&dialog.folder, &names);
                dialog.load_branches();
                dialog.ask_service();
            }
        });
    }

    fn repository(&self) -> Option<Repository> {
        let chosen = self.folder.selected() as usize;
        self.repositories.borrow().get(chosen).cloned()
    }

    fn load_branches(self: &Rc<Self>) {
        self.branches.take();
        self.commits.take();
        self.update();
        let Some(repository) = self.repository() else {
            return;
        };
        let cancel = self.reading.start();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let current = repository.pushed_branch().map(str::to_owned);
            let found = gio::spawn_blocking(move || {
                git::remote_branches(&repository.top, repository.remote(), MOST_BRANCHES, &cancel)
            })
            .await;
            if let (Some(dialog), Ok(Some(found))) = (weak.upgrade(), found) {
                let branches = current_first(found, current);
                dialog.fill(&dialog.branch, &branches);
                dialog.nothing_pushed.set(branches.is_empty());
                dialog.branches.replace(branches);
                dialog.load_commits();
            }
        });
    }

    fn chosen_branch(&self) -> Option<String> {
        let chosen = self.branch.selected() as usize;
        self.branches.borrow().get(chosen).cloned()
    }

    fn load_commits(self: &Rc<Self>) {
        self.commits.take();
        self.update();
        let (Some(repository), Some(branch)) = (self.repository(), self.chosen_branch()) else {
            return;
        };
        let cancel = self.reading.start();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let found = gio::spawn_blocking(move || {
                let wanted = (repository.remote(), branch.as_str());
                git::remote_commits(&repository.top, wanted, MOST_COMMITS, &cancel)
            })
            .await;
            if let (Some(dialog), Ok(Some(found))) = (weak.upgrade(), found) {
                let names: Vec<String> = found.iter().enumerate().map(commit_name).collect();
                dialog.fill(&dialog.commit, &names);
                dialog.commits.replace(found);
                dialog.update();
            }
        });
    }

    /// Asks which commits have a result, and how many scans are left.
    fn ask_service(self: &Rc<Self>) {
        let question = self.question.get() + 1;
        self.question.set(question);
        self.known.take();
        self.update();
        let Some(repository) = self.repository() else {
            return;
        };
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let answer = ask(true, move |client| {
                work::known(client, &repository.on_github)
            })
            .await;
            let Some(dialog) = weak.upgrade() else {
                return;
            };
            if dialog.question.get() != question {
                return;
            }
            if let Ok(known) = &answer {
                super::set_scans_left(known.scans_left);
            }
            dialog.known.replace(Some(answer));
            dialog.update();
        });
    }

    fn chosen_commit(&self) -> Option<Commit> {
        let chosen = self.commit.selected() as usize;
        self.commits.borrow().get(chosen).cloned()
    }

    fn offer(&self) -> Offer {
        let known = self.known.borrow();
        let known = known.as_ref().and_then(|answer| answer.as_ref().ok());
        offer(known, self.chosen_commit().as_ref(), self.force.get())
    }

    fn update(&self) {
        let offer = self.offer();
        let left = scans_left().unwrap_or_default();
        self.note.set_text(&match &offer {
            Offer::Wait => String::new(),
            Offer::Scan { left } => i18n::count_u64("security_uses_one", u64::from(*left)),
            Offer::NoneLeft => tr("No scans left"),
            Offer::Show(_) => tr("Already scanned"),
        });
        let shows = matches!(offer, Offer::Show(_));
        self.again.set_visible(shows && left > 0);
        self.confirm
            .set_label(&tr(if shows { "Show results" } else { "Scan" }));
        self.confirm
            .set_sensitive(matches!(offer, Offer::Scan { .. } | Offer::Show(_)));
        self.error.set_visible(false);
        if let Some(Err(trouble)) = self.known.borrow().as_ref()
            && *trouble != Trouble::Outdated
        {
            self.show_error(trouble.explanation().title);
        } else if self.nothing_pushed.get() {
            self.show_error("This branch is not on GitHub yet");
        }
    }

    fn show_error(&self, message: &str) {
        self.error.set_text(&tr(message));
        self.error.set_visible(true);
    }

    fn pushed(&self) -> Option<Pushed> {
        let repository = self.repository()?;
        Some(Pushed {
            remote: repository.remote().to_owned(),
            top: repository.top,
            repository: repository.on_github,
            branch: self.chosen_branch()?,
            commit: self.chosen_commit()?.id,
        })
    }

    fn submit(&self) {
        let Some(pushed) = self.pushed() else {
            return;
        };
        match self.offer() {
            Offer::Scan { .. } => {
                watch::start(&self.project, pushed, self.force.get());
                self.close();
            }
            Offer::Show(scan) => self.show_results(pushed, &scan),
            Offer::Wait | Offer::NoneLeft => {}
        }
    }

    fn show_results(&self, pushed: Pushed, scan: &Scan) {
        let last = standing(&self.project).and_then(|standing| standing.last);
        if last.is_none_or(|last| last.of.scan != scan.id)
            && let Some(Ok(known)) = self.known.borrow().as_ref()
        {
            let workspace = known.workspace.clone();
            watch::adopt(&self.project, pushed, workspace, scan.id.clone());
        }
        self.close();
        if let Some(view) = self.view.upgrade() {
            widgets::go_to(&view, ScanPage::Results(&self.project));
        }
    }

    fn close(&self) {
        let close = self.close.borrow().clone();
        if let Some(close) = close {
            close();
        }
    }
}

fn offer(known: Option<&Known>, commit: Option<&Commit>, force: bool) -> Offer {
    let (Some(known), Some(commit)) = (known, commit) else {
        return Offer::Wait;
    };
    let earlier = known.scans.iter().find(|scan| scan.commit_sha == commit.id);
    match earlier {
        Some(scan) if !force => Offer::Show(scan.clone()),
        _ if known.scans_left == 0 => Offer::NoneLeft,
        _ => Offer::Scan {
            left: known.scans_left,
        },
    }
}

fn current_first(mut branches: Vec<String>, current: Option<String>) -> Vec<String> {
    if let Some(current) = current {
        branches.retain(|branch| *branch != current);
        branches.insert(0, current);
    }
    branches
}

fn commit_name((index, commit): (usize, &Commit)) -> String {
    if index == 0 {
        return rust_i18n::t!("Latest: %{subject}", subject = commit.subject).into_owned();
    }
    rust_i18n::t!(
        "%{label}: %{value}",
        label = modified_date_for_seconds(commit.time, DateDisplay::Preferred),
        value = commit.subject
    )
    .into_owned()
}

fn shortened(entry: &str) -> String {
    match entry.char_indices().nth(LONGEST_ENTRY) {
        Some((end, _)) => format!("{}…", &entry[..end]),
        None => entry.to_owned(),
    }
}

#[cfg(test)]
mod tests;
