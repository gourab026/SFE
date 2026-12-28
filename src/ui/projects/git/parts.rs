// SPDX-License-Identifier: MIT

//! Small widgets that several parts of the Git page share.

use std::path::Path;

use gtk::{glib, prelude::*};

use crate::{
    assets,
    i18n::tr,
    services::git::{Change, ChangedFile, Count},
    ui::accessibility,
    util::{DateDisplay, modified_date_for_seconds},
};

const ICON_SIZE: i32 = 14;
/// Longer names are cut in the middle, where they differ least.
const NAME_CHARS: i32 = 28;

pub(super) fn label(text: &str, class: &str) -> gtk::Label {
    let label = gtk::Label::new(Some(text));
    if !class.is_empty() {
        label.add_css_class(class);
    }
    label.set_xalign(0.0);
    label
}

/// Takes the room that is left, and is cut when there is too little.
pub(super) fn filling(text: &str, class: &str) -> gtk::Label {
    let label = label(text, class);
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    label.set_hexpand(true);
    label.set_width_chars(1);
    label.set_max_width_chars(1);
    label
}

/// As wide as its text, but cut when there is too little room.
pub(super) fn yielding(text: &str, class: &str) -> gtk::Label {
    let label = filling(text, class);
    label.set_hexpand(false);
    label.set_max_width_chars(-1);
    label
}

/// The path of the file that shows below. Its end says the most.
pub(super) fn title(path: &Path) -> gtk::Label {
    let title = yielding(&path.to_string_lossy(), "git-strong");
    title.set_ellipsize(gtk::pango::EllipsizeMode::Start);
    title
}

/// Moves what follows to the far side.
pub(super) fn room() -> gtk::Box {
    gtk::Box::builder().hexpand(true).build()
}

/// Such as `Today 09:12`, or the day with its time.
pub(super) fn moment(seconds: i64) -> String {
    let date = || modified_date_for_seconds(seconds, DateDisplay::WithTime);
    let at = glib::DateTime::from_unix_local(seconds).ok();
    let (Some(at), Some(today)) = (at, glib::DateTime::now_local().ok()) else {
        return date();
    };
    let yesterday = today.add_days(-1).ok();
    let day = if at.ymd() == today.ymd() {
        "Today"
    } else if yesterday.is_some_and(|yesterday| at.ymd() == yesterday.ymd()) {
        "Yesterday"
    } else {
        return date();
    };
    let time = at.format("%H:%M").unwrap_or_default();
    format!("{} {time}", tr(day))
}

pub(super) fn button(text: &str) -> gtk::Button {
    let button = gtk::Button::with_label(&tr(text));
    button.add_css_class("settings-action-button");
    button.set_valign(gtk::Align::Center);
    button
}

/// A button that is only its text, for the less important actions.
pub(super) fn action(text: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .label(tr(text))
        .has_frame(false)
        .valign(gtk::Align::Center)
        .build();
    button.add_css_class("git-action");
    button
}

/// An icon, a text and a number that shows only when there is one.
pub(super) struct Tool {
    pub(super) button: gtk::Button,
    pub(super) text: gtk::Label,
    number: gtk::Label,
}

impl Tool {
    pub(super) fn new(icon: &str, text: &str, number_class: &str) -> Self {
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 7);
        content.append(&assets::primary_icon(icon, ICON_SIZE));
        let name = text;
        let text = label(text, "");
        content.append(&text);
        let number = label("", "git-number");
        if !number_class.is_empty() {
            number.add_css_class(number_class);
        }
        number.set_visible(false);
        content.append(&number);
        let button = gtk::Button::builder()
            .child(&content)
            .valign(gtk::Align::Center)
            .build();
        button.add_css_class("settings-action-button");
        if !name.is_empty() {
            accessibility::set_label(&button, name);
        }
        Self {
            button,
            text,
            number,
        }
    }

    pub(super) fn set_number(&self, number: usize) {
        self.number.set_text(&number.to_string());
        self.number.set_visible(number > 0);
    }

    /// Marks that it opens something below itself.
    pub(super) fn with_arrow(self) -> Self {
        if let Some(content) = self.button.child().and_downcast::<gtk::Box>() {
            content.append(&assets::primary_icon(assets::icons::CHEVRON_DOWN, 12));
        }
        self
    }
}

/// What the next commit makes of a file says more than a later edit of it. `None`
/// for a file with a conflict.
pub(super) fn change_of(file: &ChangedFile) -> Option<Change> {
    file.ticked.or(file.unticked).filter(|_| !file.conflict)
}

/// `None` stands for a file with a conflict.
pub(super) fn letter(change: Option<Change>) -> gtk::Label {
    let (letter, class) = match change {
        Some(Change::New | Change::Copied) => ("A", "git-added"),
        Some(Change::Modified) => ("M", "git-changed"),
        Some(Change::Deleted) => ("D", "git-removed"),
        Some(Change::Renamed) => ("R", "git-moved"),
        None => ("C", "git-conflict"),
    };
    let label = label(letter, "git-letter");
    label.add_css_class(class);
    label.set_xalign(0.5);
    accessibility::set_label(&label, &change_name(change));
    label
}

/// Gained and lost lines, such as `+10 −2`.
pub(super) fn counts(count: Option<Count>) -> gtk::Box {
    let numbers = gtk::Box::new(gtk::Orientation::Horizontal, 7);
    numbers.set_valign(gtk::Align::Center);
    let Count { added, removed } = count.unwrap_or_default();
    for (sign, number, class) in [("+", added, "git-added"), ("−", removed, "git-removed")] {
        if number > 0 {
            let label = label(&format!("{sign}{number}"), "git-small");
            label.add_css_class(class);
            numbers.append(&label);
        }
    }
    numbers
}

/// A file's name, and the folder it is in, inside the repository.
pub(super) fn split(path: &Path) -> (String, String) {
    let text = path.to_string_lossy();
    let name_from = text.trim_end_matches('/').rfind('/').map_or(0, |at| at + 1);
    let (folder, name) = text.split_at(name_from);
    (name.to_owned(), folder.trim_end_matches('/').to_owned())
}

/// The letter, the name, the folder and the lines of a changed file.
pub(super) fn file_content(change: Option<Change>, path: &Path, count: Option<Count>) -> gtk::Box {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 9);
    content.append(&letter(change));
    let (name, folder) = split(path);
    let name = label(&name, "");
    name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    name.set_max_width_chars(NAME_CHARS);
    content.append(&name);
    content.append(&filling(&folder, "git-quiet"));
    content.append(&counts(count));
    content
}

/// What a changed file is called when it is read out.
pub(super) fn file_name(change: Option<Change>, path: &Path) -> String {
    let (change, path) = (change_name(change), path.to_string_lossy());
    rust_i18n::t!("%{label}: %{value}", label = change, value = path).into_owned()
}

fn change_name(change: Option<Change>) -> String {
    tr(match change {
        Some(Change::New | Change::Copied) => "Added",
        Some(Change::Modified) => "Modified",
        Some(Change::Deleted) => "Deleted",
        Some(Change::Renamed) => "Renamed",
        None => "Conflict",
    })
}

/// The bar above or below a list.
pub(super) fn strip(class: &str) -> gtk::Box {
    let strip = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    strip.add_css_class("git-strip");
    strip.add_css_class(class);
    strip
}

/// Marks the row of the chosen entry among `rows`, which start with number `first`.
/// The rows stay, and with them the keyboard's place.
pub(super) fn mark_selected(rows: &gtk::Box, first: usize, selected: Option<usize>) {
    let mut row = rows.first_child();
    let mut index = first;
    while let Some(shown) = row {
        if Some(index) == selected {
            shown.add_css_class("selected");
        } else {
            shown.remove_css_class("selected");
        }
        row = shown.next_sibling();
        index += 1;
    }
}

pub(super) fn clear(content: &gtk::Box) {
    while let Some(child) = content.first_child() {
        content.remove(&child);
    }
}
