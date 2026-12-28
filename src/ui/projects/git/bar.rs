// SPDX-License-Identifier: MIT

//! Which repository and branch show, and the buttons that contact a server.

use std::{
    path::{Path, PathBuf},
    rc::Weak,
};

use gtk::{glib, prelude::*};

use super::{
    Git, on_click,
    online::Request,
    parts::{Tool, label},
};
use crate::{
    assets::icons,
    i18n::tr,
    services::git::Look,
    ui::{accessibility, controls::segmented_control, settings::WrapRow},
    util::{DateDisplay, modified_date_for_seconds},
};

const LONGEST_NAME: i32 = 28;
/// A longer name is cut before the row wraps, a shorter one is not.
const LEAST_NAME: usize = 12;

pub(super) struct Bar {
    pub(super) widget: WrapRow,
    place: Tool,
    branch: Tool,
    parts: gtk::Box,
    part_buttons: Vec<gtk::ToggleButton>,
    changes: gtk::Label,
    age: gtk::Label,
    fetch: Tool,
    pull: Tool,
    push: Tool,
    server: gtk::Box,
}

impl Bar {
    pub(super) fn new(git: &Weak<Git>) -> Self {
        let place = Tool::new(icons::FOLDER, "", "").with_arrow();
        let branch = Tool::new(icons::GIT_BRANCH, "", "").with_arrow();
        for tool in [&place, &branch] {
            tool.text.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
            tool.text.set_max_width_chars(LONGEST_NAME);
        }
        let age = label("", "git-quiet");
        let fetch = Tool::new(icons::REFRESH, &tr("Fetch"), "");
        let pull = Tool::new(icons::ARROW_DOWN, &tr("Pull"), "git-moved");
        let push = Tool::new(icons::ARROW_UP, &tr("Push"), "git-added");
        for (tool, request) in [
            (&fetch, Request::Fetch),
            (&pull, Request::Pull),
            (&push, Request::Push(None)),
        ] {
            on_click(&tool.button, git, move |git| git.go_online(request.clone()));
        }
        on_click(&place.button, git, super::remotes::pick_repository);
        on_click(&branch.button, git, super::branches::open);
        let left = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        left.set_hexpand(true);
        left.append(&place.button);
        left.append(&branch.button);
        let (parts, part_buttons) = segmented_control(&["Changes", "History"], 0);
        parts.set_valign(gtk::Align::Center);
        for button in &part_buttons {
            button.set_hexpand(false);
        }
        let changes = add_number(&part_buttons[0]);
        let weak = git.clone();
        part_buttons[1].connect_toggled(move |button| {
            if let Some(git) = weak.upgrade() {
                git.turn_to(button.is_active());
            }
        });
        left.append(&parts);
        let server = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        server.append(&age);
        for tool in [&fetch, &pull, &push] {
            server.append(&tool.button);
        }
        let widget = WrapRow::new(8);
        widget.append(&left);
        widget.append(&server);
        Self {
            widget,
            place,
            branch,
            parts,
            part_buttons,
            changes,
            age,
            fetch,
            pull,
            push,
            server,
        }
    }

    pub(super) fn show_place(&self, top: Option<&Path>, all: &[PathBuf]) {
        let name = top.map(name_of).unwrap_or_default();
        show_name(&self.place, &name);
        accessibility::set_label(&self.place.button, &tr("Repository"));
        self.place.button.set_visible(all.len() > 1);
        self.branch.button.set_visible(false);
        self.parts.set_visible(false);
        self.server.set_visible(false);
    }

    pub(super) fn show(&self, look: &Look) {
        let branch = look.branch.clone().unwrap_or_else(|| tr("Not on a branch"));
        show_name(&self.branch, &branch);
        accessibility::set_label(&self.branch.button, &branch);
        self.branch.button.set_visible(true);
        self.parts.set_visible(true);
        self.changes.set_text(&look.files.len().to_string());
        self.changes.set_visible(!look.files.is_empty());
        self.server.set_visible(true);
        self.pull.set_number(look.to_pull());
        self.push.set_number(look.to_push());
        self.fetch.button.set_sensitive(!look.remotes.is_empty());
        let has_commit = look.head.is_some();
        let follows = look
            .current()
            .is_some_and(|branch| branch.upstream.is_some());
        self.pull.button.set_sensitive(has_commit && follows);
        self.push
            .button
            .set_sensitive(has_commit && look.branch.is_some());
    }

    /// Hides what needs a repository that can be read.
    pub(super) fn show_closed(&self) {
        self.branch.button.set_visible(false);
        self.parts.set_visible(false);
        self.server.set_visible(false);
    }

    pub(super) fn choose(&self, history: bool) {
        self.part_buttons[usize::from(history)].set_active(true);
    }

    pub(super) fn show_age(&self, fetched: Option<i64>) {
        let text =
            fetched.map(|at| rust_i18n::t!("Fetched %{date}", date = since(at)).into_owned());
        self.age.set_text(&text.unwrap_or_default());
    }

    /// Only one thing at a time goes to the server.
    pub(super) fn set_busy(&self) {
        for tool in [&self.fetch, &self.pull, &self.push] {
            tool.button.set_sensitive(false);
        }
    }

    pub(super) fn branch_button(&self) -> &gtk::Button {
        &self.branch.button
    }

    pub(super) fn place_button(&self) -> &gtk::Button {
        &self.place.button
    }
}

fn show_name(tool: &Tool, name: &str) {
    let least = name.chars().count().min(LEAST_NAME);
    tool.text.set_text(name);
    tool.text.set_width_chars(i32::try_from(least).unwrap_or(1));
}

/// How many files changed, beside the name of the part that lists them.
fn add_number(button: &gtk::ToggleButton) -> gtk::Label {
    let number = label("", "git-number");
    number.add_css_class("git-changed");
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    content.set_halign(gtk::Align::Center);
    let name = button.child();
    button.set_child(Some(&content));
    if let Some(name) = name {
        content.append(&name);
    }
    content.append(&number);
    accessibility::set_label(button, &tr("Changes"));
    number
}

/// Only the time when it was today.
fn since(seconds: i64) -> String {
    let at = glib::DateTime::from_unix_local(seconds).ok();
    let now = glib::DateTime::now_local().ok();
    match (at, now) {
        (Some(at), Some(now)) if at.ymd() == now.ymd() => {
            at.format("%H:%M").unwrap_or_default().into()
        }
        _ => modified_date_for_seconds(seconds, DateDisplay::WithTime),
    }
}

pub(super) fn name_of(top: &Path) -> String {
    let name = top.file_name().unwrap_or(top.as_os_str());
    name.to_string_lossy().into_owned()
}
