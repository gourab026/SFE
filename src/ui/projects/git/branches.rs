// SPDX-License-Identifier: MIT

//! The list of branches below the bar, and what can be done with one.

use std::rc::Rc;

use gtk::prelude::*;

use super::{
    Git,
    messages::{Message, Tone},
    parts::{action, filling, label, strip},
    remotes::{Choice, offer},
};
use crate::{
    assets::{self, icons},
    i18n::{self, tr},
    services::git::{Branch, Changer, Denied, Look},
    ui::{
        accessibility,
        controls::{
            ModalTone, form_entry, message_dialog_layout, modal_layout, pane_header_action,
        },
        paged::{PagedList, ROWS},
        projects::dialogs::{error_label, labelled_entry, present, show_error},
    },
    util::{DateDisplay, modified_date_for_seconds},
};

const WIDTH: i32 = 520;

/// The part of the list on this computer, or the one on servers.
struct Section {
    title: gtk::Label,
    list: Rc<PagedList>,
}

impl Section {
    fn new(parent: &gtk::Box, title: &str) -> Self {
        let title = label(&tr(title), "git-quiet");
        title.add_css_class("git-section");
        parent.append(&title);
        let list = PagedList::new(ROWS, 0);
        list.append_to(parent);
        Self { title, list }
    }

    fn show(&self, rows: &[gtk::Widget]) {
        self.title.set_visible(!rows.is_empty());
        self.list.rows.set_visible(!rows.is_empty());
        self.list.show(rows);
    }
}

pub(super) fn open(git: &Git) {
    let Some(look) = git.seen() else {
        return;
    };
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.set_width_request(WIDTH);
    let find = form_entry();
    find.set_placeholder_text(Some(&tr("Find a branch")));
    accessibility::set_label(&find, &tr("Find a branch"));
    find.add_css_class("git-find");
    content.append(&find);
    let sections = [
        Section::new(&content, "On this computer"),
        Section::new(&content, "On the server"),
    ];
    let popover = gtk::Popover::builder()
        .child(&content)
        .has_arrow(false)
        .halign(gtk::Align::Start)
        .build();
    popover.add_css_class("git-popover");
    content.append(&foot(git, &popover));
    let (weak, below) = (git.weak.clone(), popover.downgrade());
    let show = move |query: &str| {
        let (Some(git), Some(popover)) = (weak.upgrade(), below.upgrade()) else {
            return;
        };
        for (section, remote) in sections.iter().zip([false, true]) {
            let found = matching(&look, query, remote);
            let rows = found.iter().map(|branch| row(&git, &popover, branch));
            section.show(&rows.collect::<Vec<_>>());
        }
    };
    show("");
    find.connect_changed(move |find| show(&find.text()));
    popover.set_parent(git.bar.branch_button());
    popover.connect_closed(|popover| popover.unparent());
    popover.popup();
    find.grab_focus();
}

/// The newest first. A server's branch that one here follows is left out.
fn matching<'a>(look: &'a Look, query: &str, remote: bool) -> Vec<&'a Branch> {
    let query = query.trim().to_lowercase();
    let is_followed = |name: &str| {
        let mut upstreams = look.branches.iter().filter_map(|b| b.upstream.as_ref());
        upstreams.any(|upstream| upstream.name == name)
    };
    let mut found: Vec<_> = look
        .branches
        .iter()
        .filter(|branch| branch.remote == remote && !(remote && is_followed(&branch.name)))
        .filter(|branch| branch.name.to_lowercase().contains(&query))
        .collect();
    found.sort_by_key(|branch| (!branch.current, std::cmp::Reverse(branch.changed)));
    found
}

fn row(git: &Git, popover: &gtk::Popover, branch: &Branch) -> gtk::Widget {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 9);
    row.add_css_class("git-row");
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 9);
    let icon = if branch.current {
        row.add_css_class("selected");
        icons::CHECK
    } else {
        icons::GIT_BRANCH
    };
    content.append(&assets::primary_icon(icon, 14));
    let name = filling(&branch.name, "");
    name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    content.append(&name);
    let tracking = branch.upstream.as_ref().and_then(|up| up.tracking);
    let tracking = tracking.unwrap_or_default();
    for (kind, count, class) in [
        ("commits_to_push", tracking.ahead, "git-added"),
        ("commits_to_pull", tracking.behind, "git-moved"),
    ] {
        if count > 0 {
            let text = label(&i18n::count(kind, count), "git-small");
            text.add_css_class(class);
            content.append(&text);
        }
    }
    let changed = modified_date_for_seconds(branch.changed, DateDisplay::Preferred);
    content.append(&label(&changed, "git-quiet"));
    let main = gtk::Button::builder()
        .child(&content)
        .has_frame(false)
        .hexpand(true)
        .build();
    main.add_css_class("git-row-main");
    accessibility::set_label(&main, &branch.name);
    on_choice(&main, git, popover, {
        let branch = branch.clone();
        move |git| switch(git, &branch)
    });
    row.append(&main);
    if !branch.remote {
        row.append(&more_button(git, popover, branch));
    }
    row.upcast()
}

fn more_button(git: &Git, popover: &gtk::Popover, branch: &Branch) -> gtk::Button {
    let button = gtk::Button::builder()
        .child(&assets::primary_icon(icons::ELLIPSIS, 14))
        .has_frame(false)
        .build();
    pane_header_action(&button);
    let name = rust_i18n::t!("Actions for %{name}", name = branch.name);
    accessibility::set_tooltip_and_label(&button, &name);
    let (weak, branch, below) = (git.weak.clone(), branch.clone(), popover.downgrade());
    button.connect_clicked(move |button| {
        let Some(git) = weak.upgrade() else {
            return;
        };
        let choice = |name: &str, run: fn(&Git, &Branch)| -> Choice {
            let (branch, below) = (branch.clone(), below.clone());
            let run = move |git: &Git| {
                if let Some(popover) = below.upgrade() {
                    popover.popdown();
                }
                run(git, &branch);
            };
            (tr(name), Box::new(run))
        };
        let mut choices = vec![choice("Rename…", rename)];
        if !branch.current {
            choices.push(choice("Delete…", delete));
        }
        offer(&git, button, choices);
    });
    button
}

fn foot(git: &Git, popover: &gtk::Popover) -> gtk::Box {
    let foot = strip("foot");
    foot.set_spacing(18);
    foot.set_margin_top(6);
    let new = action("New branch…");
    let moving = action("Move changes to a new branch…");
    foot.append(&new);
    foot.append(&moving);
    let look = git.seen();
    let has_commit = look.as_ref().is_some_and(|look| look.head.is_some());
    let has_changes = look.is_some_and(|look| !look.files.is_empty());
    new.set_sensitive(has_commit);
    moving.set_visible(has_commit && has_changes);
    on_choice(&new, git, popover, |git| {
        let head = git.seen().and_then(|look| look.head.clone());
        if let Some(head) = head {
            create_at(git, head);
        }
    });
    on_choice(&moving, git, popover, move_changes);
    foot
}

/// Closes the list first, so a dialog does not open behind it.
fn on_choice(
    button: &gtk::Button,
    git: &Git,
    popover: &gtk::Popover,
    run: impl Fn(&Git) + 'static,
) {
    let (git, popover) = (git.weak.clone(), popover.downgrade());
    button.connect_clicked(move |_| {
        if let Some(popover) = popover.upgrade() {
            popover.popdown();
        }
        if let Some(git) = git.upgrade() {
            run(&git);
        }
    });
}

fn switch(git: &Git, branch: &Branch) {
    if branch.current {
        return;
    }
    let (name, remote) = (branch.name.clone(), branch.remote);
    git.act(
        move |changer| {
            if remote {
                changer.follow(&name)
            } else {
                changer.switch(&name)
            }
        },
        |git, ()| git.notice.hide(),
    );
}

/// Makes a branch at `commit`. With changes that are not committed the user stays where
/// they are, as those belong to the branch they were made on.
pub(super) fn create_at(git: &Git, commit: String) {
    let head = git.seen().and_then(|look| look.head.clone());
    let is_clean = git.seen().is_some_and(|look| look.files.is_empty());
    let goes_there = is_clean && head.as_ref() == Some(&commit);
    let naming = Naming {
        title: "New branch",
        subtitle: if goes_there {
            "You switch to it right away."
        } else {
            "You stay on the branch you are on."
        },
        confirm: "Create",
        name: "",
    };
    ask_name(git, &naming, move |changer, name| {
        if goes_there {
            changer.create_branch(name)
        } else {
            changer.add_branch(name, &commit)
        }
    });
}

fn move_changes(git: &Git) {
    let naming = Naming {
        title: "Move changes to a new branch",
        subtitle: "You switch to it and your changes come along.",
        confirm: "Create",
        name: "",
    };
    ask_name(git, &naming, |changer, name| changer.create_branch(name));
}

fn rename(git: &Git, branch: &Branch) {
    let naming = Naming {
        title: "Rename branch",
        subtitle: "Its name on the server does not change.",
        confirm: "Rename",
        name: &branch.name,
    };
    let old = branch.name.clone();
    ask_name(git, &naming, move |changer, name| {
        changer.rename_branch(&old, name)
    });
}

struct Naming<'a> {
    title: &'a str,
    subtitle: &'a str,
    confirm: &'a str,
    /// What the field starts with.
    name: &'a str,
}

fn ask_name(
    git: &Git,
    naming: &Naming<'_>,
    job: impl Fn(&Changer, &str) -> Result<(), Denied> + Clone + Send + 'static,
) {
    let layout = modal_layout(
        icons::GIT_BRANCH,
        &tr(naming.title),
        &tr(naming.subtitle),
        &tr(naming.confirm),
    );
    let entry = labelled_entry(&layout.body, "Name", "");
    entry.set_text(naming.name);
    let error = error_label(&layout.body);
    let Some(close) = present(&git.widget, &layout) else {
        return;
    };
    entry.grab_focus();
    let git = git.weak.clone();
    layout.confirm.connect_clicked(move |_| {
        let name = entry.text().trim().to_owned();
        let Some(git) = git.upgrade() else {
            return;
        };
        if name.is_empty() {
            show_error(&error, "Enter a name");
            return;
        }
        let (job, close, error) = (job.clone(), close.clone(), error.clone());
        git.act_or(
            move |changer| job(changer, &name),
            move |git, result| match result {
                Ok(()) => close(),
                Err(Denied::BadName) => {
                    show_error(&error, "Git does not allow this branch name");
                }
                Err(denied) => {
                    close();
                    git.show_denied(&denied);
                }
            },
        );
    });
}

/// Asks first when commits would be left on no branch and no server.
fn delete(git: &Git, branch: &Branch) {
    let (name, doomed) = (branch.name.clone(), branch.clone());
    git.act(
        move |changer| changer.commits_only_on(&name),
        move |git, commits| {
            if commits == 0 {
                delete_now(git, doomed);
            } else {
                confirm_delete(git, doomed, commits);
            }
        },
    );
}

fn confirm_delete(git: &Git, branch: Branch, commits: usize) {
    let title = rust_i18n::t!("Delete “%{name}”?", name = branch.name);
    let layout = message_dialog_layout(
        icons::TRASH,
        &title,
        &i18n::count("commits_only_there", commits),
        &tr("Delete branch"),
        ModalTone::Danger,
    );
    let Some(close) = present(&git.widget, &layout) else {
        return;
    };
    let git = git.weak.clone();
    layout.confirm.connect_clicked(move |_| {
        close();
        if let Some(git) = git.upgrade() {
            delete_now(&git, branch.clone());
        }
    });
}

fn delete_now(git: &Git, branch: Branch) {
    let gone = branch.clone();
    git.act(
        move |changer| changer.delete_branch(&gone.name, &gone.id),
        move |git, ()| {
            let title = rust_i18n::t!("Deleted “%{name}”", name = branch.name);
            let message = Message {
                tone: Tone::Done,
                title: title.into_owned(),
                text: String::new(),
            };
            let weak = git.weak.clone();
            let back = move || {
                let branch = branch.clone();
                if let Some(git) = weak.upgrade() {
                    git.act(
                        move |changer| changer.bring_back(&branch.name, &branch.id),
                        |git, ()| git.notice.hide(),
                    );
                }
            };
            git.notice.show(&message, Some(("Undo", Box::new(back))));
        },
    );
}

#[cfg(test)]
mod tests;
