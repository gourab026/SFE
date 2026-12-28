// SPDX-License-Identifier: MIT

//! Writes a commit, changes the last one, or takes it back.

use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

use gtk::prelude::*;

use super::{
    Git, on_click,
    parts::{action, button, filling, label, strip},
    risks,
};
use crate::{
    i18n::{self, tr},
    services::git::{Changer, Checks, Denied, Look},
    ui::{
        accessibility,
        controls::{form_check_button, form_entry, form_label},
        projects::dialogs::{buffer_text, text_area},
    },
};

const DESCRIPTION_HEIGHT: i32 = 52;
const LONGEST_LABEL: i32 = 34;

pub(super) struct CommitBox {
    pub(super) widget: gtk::Box,
    form: gtk::Box,
    summary: gtk::Entry,
    description: gtk::TextBuffer,
    commit: gtk::Button,
    amend: gtk::CheckButton,
    last: gtk::Box,
    last_text: gtk::Label,
    look: RefCell<Option<Rc<Look>>>,
    /// The message of the last commit, put into empty fields to amend it.
    filled: RefCell<Option<String>>,
    running: Cell<bool>,
}

impl CommitBox {
    pub(super) fn new(git: &Weak<Git>) -> Self {
        let form = gtk::Box::new(gtk::Orientation::Vertical, 5);
        form.add_css_class("git-form");
        let summary = form_entry();
        let (scroll, text) = text_area(DESCRIPTION_HEIGHT);
        for (name, field) in [
            ("Summary", summary.upcast_ref::<gtk::Widget>()),
            ("Description", scroll.upcast_ref()),
        ] {
            form.append(&form_label(&tr(name)));
            form.append(field);
        }
        accessibility::set_label(&summary, &tr("Summary"));
        accessibility::set_label(&text, &tr("Description"));
        let commit = button("Commit");
        commit.add_css_class("primary");
        let amend = form_check_button(&tr("Amend last commit"));
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        buttons.set_margin_top(5);
        commit.set_halign(gtk::Align::Start);
        commit.set_hexpand(true);
        buttons.append(&commit);
        buttons.append(&amend);
        form.append(&buttons);
        let last = strip("foot");
        last.append(&label(&tr("Last commit"), "git-quiet"));
        let last_text = filling("", "git-small");
        last.append(&last_text);
        let undo = action("Undo");
        last.append(&undo);
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.append(&form);
        widget.append(&last);
        on_click(&commit, git, |git| git.commit.commit(git));
        on_click(&undo, git, |git| git.commit.undo(git));
        let new = Self {
            widget,
            form,
            summary,
            description: text.buffer(),
            commit,
            amend,
            last,
            last_text,
            look: RefCell::default(),
            filled: RefCell::default(),
            running: Cell::default(),
        };
        new.follow(git);
        new
    }

    fn follow(&self, git: &Weak<Git>) {
        let weak = git.clone();
        self.summary.connect_changed(move |_| {
            if let Some(git) = weak.upgrade() {
                git.commit.update();
            }
        });
        let weak = git.clone();
        self.summary.connect_activate(move |_| {
            if let Some(git) = weak.upgrade() {
                git.commit.commit(&git);
            }
        });
        let weak = git.clone();
        self.amend.connect_toggled(move |_| {
            if let Some(git) = weak.upgrade() {
                git.commit.fill(&git);
                git.commit.update();
            }
        });
    }

    pub(super) fn show(&self, look: &Rc<Look>) {
        self.look.replace(Some(look.clone()));
        let changeable = look.head.is_some() && !look.last_sent && look.unfinished.is_none();
        self.last.set_visible(changeable);
        self.amend.set_visible(changeable);
        if !changeable {
            self.amend.set_active(false);
        }
        let last = look.last.as_ref();
        let subject = last.map(|last| last.subject.as_str()).unwrap_or_default();
        self.last_text.set_text(subject);
        self.update();
    }

    pub(super) fn clear(&self) {
        self.summary.set_text("");
        self.description.set_text("");
        self.filled.take();
        self.amend.set_active(false);
    }

    fn message(&self) -> String {
        let (summary, description) = (self.summary.text(), buffer_text(&self.description));
        let (summary, description) = (summary.trim(), description.trim());
        if description.is_empty() {
            summary.to_owned()
        } else {
            format!("{summary}\n\n{description}")
        }
    }

    fn write(&self, message: &str) {
        let (summary, description) = message.split_once('\n').unwrap_or((message, ""));
        self.summary.set_text(summary.trim());
        self.description.set_text(description.trim());
    }

    fn update(&self) {
        let look = self.look.borrow().clone();
        let Some(look) = look else {
            return;
        };
        let taken = look
            .files
            .iter()
            .filter(|file| file.ticked.is_some())
            .count();
        let amend = self.amend.is_active();
        let has_conflict = look.files.iter().any(|file| file.conflict);
        let ready = (taken > 0 || amend) && !has_conflict && look.unfinished.is_none();
        let ready = ready && !self.summary.text().trim().is_empty() && !self.running.get();
        self.commit.set_label(&label_of(&look, taken, amend));
        if let Some(label) = self.commit.child().and_downcast::<gtk::Label>() {
            label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
            label.set_max_width_chars(LONGEST_LABEL);
        }
        self.commit.set_sensitive(ready);
        // With nothing to commit there is only the last commit to say something about.
        self.form.set_visible(!look.files.is_empty() || amend);
    }

    /// Puts the last message into empty fields, and takes it out again untouched.
    fn fill(&self, git: &Git) {
        if !self.amend.is_active() {
            if self
                .filled
                .take()
                .is_some_and(|text| text == self.message())
            {
                self.write("");
            }
            return;
        }
        let head = self
            .look
            .borrow()
            .as_ref()
            .and_then(|look| look.head.clone());
        let Some(head) = head.filter(|_| self.message().is_empty()) else {
            return;
        };
        git.act(
            move |changer| changer.message(&head),
            |git, message| {
                let commit = &git.commit;
                if commit.amend.is_active() && commit.message().is_empty() {
                    commit.write(&message);
                    commit.filled.replace(Some(commit.message()));
                }
            },
        );
    }

    fn commit(&self, git: &Git) {
        self.commit_after(git, git.checks());
    }

    /// The user saw what the checks found.
    pub(super) fn commit_anyway(&self, git: &Git) {
        self.commit_after(git, Checks::default());
    }

    fn commit_after(&self, git: &Git, checks: Checks) {
        let look = self.look.borrow().clone();
        let Some(look) = look.filter(|_| self.commit.is_sensitive()) else {
            return;
        };
        let (message, amend) = (self.message(), self.amend.is_active());
        let seen = look.head.clone();
        self.set_running(true);
        git.act_or(
            move |changer| {
                let risks = changer.risks(checks)?;
                if risks.is_empty() {
                    save(changer, &message, seen.as_deref(), amend)?;
                }
                Ok(risks)
            },
            |git, result| {
                git.commit.set_running(false);
                match result {
                    Ok(risks) if !risks.is_empty() => risks::ask(git, &risks),
                    Ok(_) => {
                        git.commit.clear();
                        git.notice.hide();
                    }
                    // What was typed stays for another try.
                    Err(denied) => git.show_denied(&denied),
                }
            },
        );
    }

    pub(super) fn undo(&self, git: &Git) {
        let look = self.look.borrow().clone();
        let Some(head) = look.and_then(|look| look.head.clone()) else {
            return;
        };
        git.act(
            move |changer| changer.undo_commit(&head),
            |git, message| {
                let commit = &git.commit;
                commit.amend.set_active(false);
                if commit.message().is_empty() {
                    commit.write(&message);
                }
            },
        );
    }

    fn set_running(&self, running: bool) {
        self.running.set(running);
        self.update();
    }
}

fn save(changer: &Changer, message: &str, seen: Option<&str>, amend: bool) -> Result<(), Denied> {
    if amend {
        changer.amend(message, seen.ok_or(Denied::Moved)?)?;
    } else {
        changer.commit(message, seen)?;
    }
    Ok(())
}

fn label_of(look: &Look, taken: usize, amend: bool) -> String {
    if amend {
        return tr("Amend last commit");
    }
    let files = i18n::count("files", taken);
    match &look.branch {
        _ if taken == 0 => tr("Commit"),
        Some(branch) => rust_i18n::t!(
            "Commit %{files} to %{branch}",
            files = files,
            branch = branch
        )
        .into_owned(),
        None => rust_i18n::t!("Commit %{files}", files = files).into_owned(),
    }
}
