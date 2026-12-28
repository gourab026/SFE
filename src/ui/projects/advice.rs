// SPDX-License-Identifier: MIT

//! How a piece of advice reads: what, why, one thing to do, and a way to dismiss it.

use std::time::SystemTime;

use gtk::prelude::*;

use super::{file_history, look_up::unix_seconds};
use crate::{
    assets::icons,
    i18n::{self, tr},
    model::{Location, ScanPage},
    services::projects::Advice,
    ui::{
        accessibility,
        browser::BrowserView,
        controls::pane_header_action,
        days::{day_name, local_day},
        page_parts::{label, link},
        preferences::PreferenceManager,
    },
};

pub(super) struct Row {
    pub(super) widget: gtk::Box,
    pub(super) act: gtk::Button,
    pub(super) dismiss: gtk::Button,
}

pub(super) fn now() -> i64 {
    unix_seconds(SystemTime::now()).unwrap_or_default()
}

/// `of` names the project or the repository where the advice of several stands together.
pub(super) fn row(advice: &Advice, of: Option<&str>) -> Row {
    let (icon, title, reason, action) = text(advice);
    let image = crate::assets::primary_icon(icon, 18);
    image.set_valign(gtk::Align::Start);
    let what = label(&title, "project-row-name");
    let reason = match of {
        Some(name) => {
            rust_i18n::t!("%{label}: %{value}", label = name, value = reason).into_owned()
        }
        None => reason,
    };
    let why = label(&reason, "project-row-detail");
    why.set_ellipsize(gtk::pango::EllipsizeMode::None);
    why.set_wrap(true);
    let act = link(action);
    accessibility::set_label(&act, &i18n::list([tr(action), title]));
    let words = gtk::Box::new(gtk::Orientation::Vertical, 2);
    words.set_hexpand(true);
    words.append(&what);
    words.append(&why);
    words.append(&act);
    let dismiss = gtk::Button::builder()
        .child(&crate::assets::primary_icon(icons::X, 14))
        .has_frame(false)
        .valign(gtk::Align::Start)
        .build();
    pane_header_action(&dismiss);
    accessibility::set_tooltip_and_label(&dismiss, &tr("Dismiss"));
    let widget = gtk::Box::new(gtk::Orientation::Horizontal, 11);
    widget.add_css_class("project-advice");
    widget.append(&image);
    widget.append(&words);
    widget.append(&dismiss);
    Row {
        widget,
        act,
        dismiss,
    }
}

pub(super) fn repository_name(advice: &Advice) -> Option<String> {
    match advice {
        Advice::NotCommitted { top, .. } | Advice::NotPushed { top, .. } => {
            Some(top.file_name()?.to_string_lossy().into_owned())
        }
        _ => None,
    }
}

fn text(advice: &Advice) -> (&'static str, String, String, &'static str) {
    match advice {
        Advice::Problems(problems) => (
            icons::TRIANGLE_ALERT,
            problems.found.clone(),
            tr("Found by the last security scan"),
            "Show",
        ),
        Advice::Missing(targets) => (
            icons::UNPLUG,
            i18n::count("items_missing", targets.len()),
            tr("Moved, renamed or deleted since it was added"),
            "Show",
        ),
        Advice::Waiting(files) => (
            icons::FOLDER_INPUT,
            i18n::count("files_waiting", files.len()),
            tr("They match this project’s folder rules"),
            "Review…",
        ),
        Advice::NotCommitted {
            changes,
            last_commit,
            ..
        } => (
            icons::GIT_BRANCH,
            i18n::count("changes_not_committed", *changes),
            last_commit_text(*last_commit),
            repository_action(),
        ),
        Advice::NotPushed {
            commits,
            last_commit,
            ..
        } => (
            icons::GIT_BRANCH,
            i18n::count("commits_to_push", *commits),
            last_commit_text(*last_commit),
            repository_action(),
        ),
    }
}

fn repository_action() -> &'static str {
    if PreferenceManager::shared().git_in_projects() {
        "Show"
    } else {
        "Open folder"
    }
}

fn last_commit_text(at: i64) -> String {
    let date = local_day(at).map_or_else(String::new, day_name);
    rust_i18n::t!("The last commit was on %{date}", date = date).into_owned()
}

/// Goes where `advice` on the project `id` can be followed.
pub(super) fn follow(view: &BrowserView, id: &str, advice: &Advice) {
    let location = match advice {
        Advice::Problems(_) => Location::for_scan_page(ScanPage::Results(id)),
        Advice::Missing(_) | Advice::Waiting(_) => Location::project(id),
        Advice::NotCommitted { top, .. } | Advice::NotPushed { top, .. } => {
            if PreferenceManager::shared().git_in_projects() {
                file_history::ask_for_changes(id, top)
            } else {
                Some(Location::local(top))
            }
        }
    };
    if let Some(location) = location {
        view.navigate_location(location);
    }
}

pub(super) fn dismiss(anchor: &impl IsA<gtk::Widget>, id: &str, advice: &Advice) {
    let (key, state) = (advice.key(), advice.state());
    super::update(anchor, id, move |project| {
        project.dismissed.insert(key, state);
    });
}
