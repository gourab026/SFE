// SPDX-License-Identifier: MIT

//! The commits of the branch, or those that changed one file, eight at a time.

use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::{Rc, Weak},
};

use gtk::prelude::*;

use super::{
    Git, graph,
    last::CommitView,
    on_click,
    parts::{button, clear, filling, label, strip},
};
use crate::{
    assets::{self, icons},
    i18n::tr,
    services::git::{self, Changer, Denied, GraphRow, HistoryEntry, Look},
    ui::{accessibility, controls::pane_header_action, latest::Latest, paged::ROWS},
    util::{DateDisplay, modified_date_for_seconds},
};

const AUTHOR_WIDTH: i32 = 110;
const DATE_WIDTH: i32 = 132;
const ID_WIDTH: i32 = 66;
const ID_CHARS: usize = 7;
/// More names than this at one commit are left out.
const MOST_NAMES: usize = 3;

/// The commits on screen.
#[derive(Debug, Default)]
struct Page {
    entries: Vec<HistoryEntry>,
    /// Empty for the history of a file, whose commits are not joined.
    lines: Vec<GraphRow>,
    /// `None` for the history of a file, which Git would have to read whole.
    total: Option<usize>,
    has_older: bool,
}

pub(super) struct History {
    pub(super) widget: gtk::Box,
    git: Weak<Git>,
    title: gtk::Box,
    title_text: gtk::Label,
    rows: gtk::Box,
    place: gtk::Label,
    newer: gtk::Button,
    older: gtk::Button,
    details: Rc<CommitView>,
    /// Only the commits that changed this file.
    file: RefCell<Option<PathBuf>>,
    skip: Cell<usize>,
    page: RefCell<Page>,
    selected: RefCell<Option<String>>,
    reading: Latest,
}

impl History {
    pub(super) fn new(git: &Weak<Git>) -> Self {
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 12);
        let table = gtk::Box::new(gtk::Orientation::Vertical, 0);
        table.add_css_class("git-surface");
        table.set_overflow(gtk::Overflow::Hidden);
        let title = strip("head");
        let title_text = filling("", "git-strong");
        title_text.set_ellipsize(gtk::pango::EllipsizeMode::Start);
        title.append(&title_text);
        let all = gtk::Button::builder()
            .child(&assets::primary_icon(icons::X, 14))
            .has_frame(false)
            .build();
        pane_header_action(&all);
        accessibility::set_tooltip_and_label(&all, &tr("Show all commits"));
        title.append(&all);
        let rows = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let foot = strip("foot");
        let place = filling("", "git-quiet");
        let [newer, older] = ["Newer", "Older"].map(button);
        foot.append(&place);
        foot.append(&newer);
        foot.append(&older);
        table.append(&title);
        table.append(&rows);
        table.append(&foot);
        let details = CommitView::new(git, false);
        widget.append(&table);
        widget.append(&details.widget);
        on_click(&all, git, |git| git.history.show_file(git, None));
        on_click(&newer, git, |git| git.history.turn(git, false));
        on_click(&older, git, |git| git.history.turn(git, true));
        Self {
            widget,
            git: git.clone(),
            title,
            title_text,
            rows,
            place,
            newer,
            older,
            details,
            file: RefCell::default(),
            skip: Cell::default(),
            page: RefCell::default(),
            selected: RefCell::default(),
            reading: Latest::default(),
        }
    }

    pub(super) fn forget(&self) {
        self.reading.cancel();
        self.file.take();
        self.skip.set(0);
        self.selected.take();
        self.page.take();
        clear(&self.rows);
    }

    pub(super) fn show_file(&self, git: &Git, file: Option<PathBuf>) {
        self.file.replace(file);
        self.skip.set(0);
        self.selected.take();
        self.read(git);
    }

    fn turn(&self, git: &Git, older: bool) {
        let skip = self.skip.get();
        self.skip.set(if older {
            skip + ROWS
        } else {
            skip.saturating_sub(ROWS)
        });
        self.selected.take();
        self.read(git);
    }

    pub(super) fn read(&self, git: &Git) {
        let (file, skip) = (self.file.borrow().clone(), self.skip.get());
        git.look_into(
            &self.reading,
            move |changer| match &file {
                Some(file) => page_of_file(changer, file, skip),
                None => page_of_all(changer, skip),
            },
            |git, page| git.history.show(git, page),
        );
    }

    fn show(&self, git: &Git, page: Page) {
        // Commits can be gone, such as after an undo.
        if page.entries.is_empty() && self.skip.get() > 0 {
            self.skip.set(0);
            self.read(git);
            return;
        }
        let selected = self.selected.borrow().clone();
        let is_there = page
            .entries
            .iter()
            .any(|entry| Some(&entry.id) == selected.as_ref());
        if !is_there {
            let first = page.entries.first().map(|entry| entry.id.clone());
            self.selected.replace(first);
        }
        self.page.replace(page);
        self.draw(git);
        self.show_details(git);
    }

    fn draw(&self, git: &Git) {
        let Some(look) = git.seen() else {
            return;
        };
        let page = self.page.borrow();
        let file = self.file.borrow();
        self.title.set_visible(file.is_some());
        if let Some(file) = file.as_ref() {
            self.title_text.set_text(&file.to_string_lossy());
        }
        clear(&self.rows);
        let width = graph::width_of(&page.lines);
        let room = if page.lines.is_empty() { 0 } else { width };
        self.rows.append(&heading(room));
        for (index, entry) in page.entries.iter().enumerate() {
            let line = page.lines.get(index);
            let cell = line.map(|line| graph::cell(line.clone(), width));
            self.rows.append(&self.row(&look, entry, cell));
        }
        self.place.set_text(&place_of(&page, self.skip.get()));
        self.newer.set_sensitive(self.skip.get() > 0);
        self.older.set_sensitive(page.has_older);
    }

    fn row(
        &self,
        look: &Look,
        entry: &HistoryEntry,
        line: Option<gtk::DrawingArea>,
    ) -> gtk::Button {
        let content = columns();
        if let Some(line) = &line {
            content.append(line);
        }
        let subject = filling(&entry.subject, "");
        subject.set_hexpand(false);
        subject.set_max_width_chars(-1);
        content.append(&subject);
        for (name, class) in names_of(entry).into_iter().take(MOST_NAMES) {
            let chip = label(&name, "git-chip");
            chip.add_css_class(class);
            chip.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
            chip.set_max_width_chars(24);
            content.append(&chip);
        }
        let room = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        room.set_hexpand(true);
        content.append(&room);
        if look.unsent.contains(&entry.id) {
            let unsent = label(&tr("Not pushed"), "git-small");
            unsent.add_css_class("git-added");
            content.append(&unsent);
        }
        let date = modified_date_for_seconds(entry.written, DateDisplay::WithTime);
        for (text, width) in [(entry.author.as_str(), AUTHOR_WIDTH), (&date, DATE_WIDTH)] {
            content.append(&column(text, width));
        }
        let id = column(short_id(&entry.id), ID_WIDTH);
        id.add_css_class("git-moved");
        content.append(&id);
        let row = gtk::Button::builder()
            .child(&content)
            .has_frame(false)
            .build();
        row.add_css_class("git-row-main");
        row.add_css_class("git-commit");
        if self.selected.borrow().as_ref() == Some(&entry.id) {
            row.add_css_class("selected");
        }
        accessibility::set_label(&row, &entry.subject);
        let id = entry.id.clone();
        on_click(&row, &self.git, move |git| git.history.select(git, &id));
        row
    }

    fn select(&self, git: &Git, id: &str) {
        self.selected.replace(Some(id.to_owned()));
        let page = self.page.borrow();
        // The heading comes first.
        let mut row = self.rows.first_child().and_then(|row| row.next_sibling());
        for entry in &page.entries {
            let Some(shown) = row else {
                break;
            };
            if entry.id == id {
                shown.add_css_class("selected");
            } else {
                shown.remove_css_class("selected");
            }
            row = shown.next_sibling();
        }
        drop(page);
        self.show_details(git);
    }

    fn show_details(&self, git: &Git) {
        let page = self.page.borrow();
        let selected = self.selected.borrow();
        let mut entries = page.entries.iter();
        let entry = entries.find(|entry| Some(&entry.id) == selected.as_ref());
        self.details.show(git, entry);
    }
}

fn page_of_all(changer: &Changer, skip: usize) -> Result<Page, Denied> {
    let end = skip + ROWS;
    // The lines of older commits depend on every commit before them.
    let mut entries = changer.history(None, 0, end)?;
    let commits = entries.iter();
    let mut lines = git::graph(commits.map(|entry| (entry.id.as_str(), &entry.parents[..])));
    let total = changer.history_length()?;
    let skip = skip.min(entries.len());
    Ok(Page {
        entries: entries.split_off(skip),
        lines: lines.split_off(skip),
        total: Some(total),
        has_older: total > end,
    })
}

fn page_of_file(changer: &Changer, file: &std::path::Path, skip: usize) -> Result<Page, Denied> {
    let mut entries = changer.history(Some(file), skip, ROWS + 1)?;
    let has_older = entries.len() > ROWS;
    entries.truncate(ROWS);
    Ok(Page {
        entries,
        has_older,
        ..Page::default()
    })
}

fn place_of(page: &Page, skip: usize) -> String {
    let (first, last) = (skip + 1, skip + page.entries.len());
    if page.entries.is_empty() {
        return tr("There are no commits yet");
    }
    match page.total {
        Some(total) => rust_i18n::t!(
            "%{first}–%{last} of %{total}",
            first = first,
            last = last,
            total = total
        )
        .into_owned(),
        None => format!("{first}–{last}"),
    }
}

/// The branches and tags at a commit, with a class that tells them apart.
fn names_of(entry: &HistoryEntry) -> Vec<(String, &'static str)> {
    let names = entry.names.iter().filter(|name| !name.ends_with("/HEAD"));
    names
        .map(|name| {
            if let Some(current) = name.strip_prefix("HEAD -> ") {
                (current.to_owned(), "current")
            } else if let Some(tag) = name.strip_prefix("tag: ") {
                (tag.to_owned(), "tag")
            } else {
                (name.clone(), "branch")
            }
        })
        .collect()
}

pub(super) fn short_id(id: &str) -> &str {
    id.get(..ID_CHARS).unwrap_or(id)
}

fn columns() -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Horizontal, 10)
}

fn column(text: &str, width: i32) -> gtk::Label {
    let label = filling(text, "git-quiet");
    label.set_hexpand(false);
    label.set_width_request(width);
    label
}

fn heading(room: i32) -> gtk::Box {
    let heading = columns();
    heading.add_css_class("git-heading");
    if room > 0 {
        let space = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        space.set_width_request(room);
        heading.append(&space);
    }
    heading.append(&filling(&tr("Commit"), "git-quiet"));
    for (name, width) in [
        ("Author", AUTHOR_WIDTH),
        ("Date", DATE_WIDTH),
        ("ID", ID_WIDTH),
    ] {
        heading.append(&column(&tr(name), width));
    }
    heading
}

#[cfg(test)]
mod tests;
