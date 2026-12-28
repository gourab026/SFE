// SPDX-License-Identifier: MIT

//! Which repository and branch show, and the buttons that contact a server.

use std::{
    path::{Path, PathBuf},
    rc::Weak,
};

use gtk::prelude::*;

use super::{
    Git, on_click,
    online::Request,
    parts::{Tool, label},
};
use crate::{
    assets::icons,
    i18n::tr,
    services::git::Look,
    ui::{accessibility, settings::WrapRow},
    util::{DateDisplay, modified_date_for_seconds},
};

const LONGEST_NAME: i32 = 28;

pub(super) struct Bar {
    pub(super) widget: WrapRow,
    place: Tool,
    branch: Tool,
    age: gtk::Label,
    fetch: Tool,
    pull: Tool,
    push: Tool,
    server: gtk::Box,
}

impl Bar {
    pub(super) fn new(git: &Weak<Git>) -> Self {
        let place = Tool::new(icons::FOLDER, "", "").with_arrow();
        let branch = Tool::new(icons::GIT_BRANCH, "", "");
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
        let left = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        left.set_hexpand(true);
        left.append(&place.button);
        left.append(&branch.button);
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
            age,
            fetch,
            pull,
            push,
            server,
        }
    }

    pub(super) fn show_place(&self, top: Option<&Path>, all: &[PathBuf]) {
        let name = top.map(name_of).unwrap_or_default();
        self.place.text.set_text(&name);
        accessibility::set_label(&self.place.button, &tr("Repository"));
        self.place.button.set_visible(all.len() > 1);
        self.branch.button.set_visible(false);
        self.server.set_visible(false);
    }

    pub(super) fn show(&self, look: &Look) {
        let branch = look.branch.clone().unwrap_or_else(|| tr("Not on a branch"));
        self.branch.text.set_text(&branch);
        accessibility::set_label(&self.branch.button, &branch);
        self.branch.button.set_visible(true);
        self.server.set_visible(true);
        self.pull.set_number(look.to_pull());
        self.push.set_number(look.to_push);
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
        self.server.set_visible(false);
    }

    pub(super) fn show_age(&self, fetched: Option<i64>) {
        let text = fetched.map(|at| {
            let date = modified_date_for_seconds(at, DateDisplay::WithTime);
            rust_i18n::t!("Fetched %{date}", date = date).into_owned()
        });
        self.age.set_text(&text.unwrap_or_default());
    }

    /// Only one thing at a time goes to the server.
    pub(super) fn set_busy(&self) {
        for tool in [&self.fetch, &self.pull, &self.push] {
            tool.button.set_sensitive(false);
        }
    }

    pub(super) fn place_button(&self) -> &gtk::Button {
        &self.place.button
    }
}

pub(super) fn name_of(top: &Path) -> String {
    let name = top.file_name().unwrap_or(top.as_os_str());
    name.to_string_lossy().into_owned()
}
