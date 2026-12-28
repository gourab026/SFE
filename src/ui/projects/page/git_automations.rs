// SPDX-License-Identifier: MIT

//! What SFE watches for in the project's repositories. None of it changes a file by itself.

use std::rc::{Rc, Weak};

use gtk::prelude::*;

use super::Page;
use crate::{
    assets::{self, icons},
    i18n::{self, tr},
    services::projects::{GitAutomations, Project},
    ui::{
        accessibility,
        browser::format_file_size,
        controls::{form_check_button, menu_option},
        page_parts::{clear, label},
        projects::panel::Panel,
    },
};

const ICON_SIZE: i32 = 16;
const DAYS: [u16; 5] = [1, 2, 3, 7, 14];
const MEGABYTES: [u16; 4] = [10, 25, 50, 100];

struct Watch {
    name: &'static str,
    about: &'static str,
    is_on: fn(&mut GitAutomations) -> &mut bool,
    limit: Option<Limit>,
}

#[derive(Clone, Copy)]
struct Limit {
    choices: &'static [u16],
    value: fn(&mut GitAutomations) -> &mut u16,
    say: fn(u16) -> String,
}

const WATCHES: [Watch; 7] = [
    Watch {
        name: "Remind me about uncommitted work",
        about: "Shows on Home when changes are left behind",
        is_on: |git| &mut git.remind_uncommitted,
        limit: Some(Limit {
            choices: &DAYS,
            value: |git| &mut git.uncommitted_days,
            say: after_days,
        }),
    },
    Watch {
        name: "Remind me about commits not pushed",
        about: "Shows on Home until they are pushed",
        is_on: |git| &mut git.remind_unpushed,
        limit: Some(Limit {
            choices: &DAYS,
            value: |git| &mut git.unpushed_days,
            say: after_days,
        }),
    },
    Watch {
        name: "Look for passwords and keys before a commit",
        about: "Asks before it commits a file such as .env",
        is_on: |git| &mut git.find_secrets,
        limit: None,
    },
    Watch {
        name: "Look for large files before a commit",
        about: "GitHub refuses files over 100 MB",
        is_on: |git| &mut git.find_large,
        limit: Some(Limit {
            choices: &MEGABYTES,
            value: |git| &mut git.large,
            say: over_megabytes,
        }),
    },
    Watch {
        name: "Suggest folders to ignore",
        about: "Finds build output such as node_modules",
        is_on: |git| &mut git.suggest_ignoring,
        limit: None,
    },
    Watch {
        name: "Suggest branches to delete",
        about: "Lists branches that are already merged",
        is_on: |git| &mut git.suggest_deleting,
        limit: None,
    },
    Watch {
        name: "Fetch when the project opens",
        about: "Contacts the server each time",
        is_on: |git| &mut git.fetch,
        limit: None,
    },
];

pub(super) struct Section {
    pub(super) frame: gtk::Box,
    count: gtk::Label,
    rows: gtk::Box,
}

impl Section {
    pub(super) fn new(parent: &gtk::Box) -> Self {
        let panel = Panel::new("Git");
        panel.title.set_hexpand(false);
        panel
            .head
            .prepend(&assets::primary_icon(icons::GIT_BRANCH, ICON_SIZE));
        let about = label(&tr("For every repository in this project"), "overview-note");
        about.set_hexpand(true);
        panel.head.append(&about);
        let count = label("", "overview-note");
        panel.head.append(&count);
        panel.frame.set_visible(false);
        parent.append(&panel.frame);
        Self {
            frame: panel.frame,
            count,
            rows: panel.body,
        }
    }

    fn show_count(&self, project: &Project) {
        let mut git = project.git.clone();
        let on = WATCHES.iter().filter(|watch| *(watch.is_on)(&mut git));
        let text = rust_i18n::t!("%{on} of %{all} on", on = on.count(), all = WATCHES.len());
        self.count.set_text(&text);
    }
}

pub(super) fn show(page: &Rc<Page>, project: &Project) {
    let section = &page.git_automations;
    clear(&section.rows);
    section.show_count(project);
    let names = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
    for watch in &WATCHES {
        let row = row(&Rc::downgrade(page), watch, &project.git);
        if let Some(name) = row.first_child() {
            names.add_widget(&name);
        }
        section.rows.append(&row);
    }
}

fn row(page: &Weak<Page>, watch: &'static Watch, git: &GitAutomations) -> gtk::Box {
    let mut git = git.clone();
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    row.add_css_class("git-automation");
    let check = form_check_button(&tr(watch.name));
    check.set_active(*(watch.is_on)(&mut git));
    accessibility::set_description(&check, Some(&tr(watch.about)));
    row.append(&check);
    let about = label(&tr(watch.about), "overview-note");
    about.set_hexpand(true);
    row.append(&about);
    let limit = watch.limit.map(|limit| {
        let button = limit_button(page, watch.name, limit, *(limit.value)(&mut git));
        button.set_sensitive(check.is_active());
        row.append(&button);
        button
    });
    let page = page.clone();
    check.connect_toggled(move |check| {
        let is_on = check.is_active();
        if let Some(limit) = &limit {
            limit.set_sensitive(is_on);
        }
        if let Some(page) = page.upgrade() {
            page.edit_in_place(move |project| *(watch.is_on)(&mut project.git) = is_on);
            if let Some(project) = page.project() {
                page.git_automations.show_count(&project);
            }
        }
    });
    row
}

fn limit_button(page: &Weak<Page>, name: &str, limit: Limit, current: u16) -> gtk::MenuButton {
    let menu = gtk::Box::new(gtk::Orientation::Vertical, 2);
    menu.add_css_class("column-menu");
    let popover = gtk::Popover::builder()
        .child(&menu)
        .has_arrow(false)
        .build();
    popover.add_css_class("column-popover");
    let button = gtk::MenuButton::builder()
        .popover(&popover)
        .always_show_arrow(true)
        .valign(gtk::Align::Center)
        .build();
    button.add_css_class("form-control");
    accessibility::set_label(&button, &tr(name));
    show_limit(&button, &(limit.say)(current));
    let options = limit.choices.iter().map(|&value| {
        let (option, check) = menu_option(&(limit.say)(value), value == current);
        menu.append(&option);
        (value, option, check)
    });
    let options: Rc<[_]> = options.collect();
    for (value, option, _) in options.iter() {
        let (value, page, button) = (*value, page.clone(), button.downgrade());
        let checks: Vec<_> = options
            .iter()
            .map(|(value, _, check)| (*value, check.downgrade()))
            .collect();
        option.connect_clicked(move |_| {
            for (of, check) in &checks {
                if let Some(check) = check.upgrade() {
                    check.set_visible(*of == value);
                }
            }
            if let Some(button) = button.upgrade() {
                show_limit(&button, &(limit.say)(value));
                button.popdown();
            }
            if let Some(page) = page.upgrade() {
                page.edit_in_place(move |project| *(limit.value)(&mut project.git) = value);
            }
        });
    }
    button
}

fn show_limit(button: &gtk::MenuButton, text: &str) {
    button.set_label(text);
    accessibility::set_description(button, Some(text));
}

fn after_days(days: u16) -> String {
    i18n::count("after_days", usize::from(days))
}

fn over_megabytes(megabytes: u16) -> String {
    let size = format_file_size(u64::from(megabytes) * 1_000_000);
    rust_i18n::t!("Over %{size}", size = size).into_owned()
}
