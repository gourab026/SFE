// SPDX-License-Identifier: MIT

//! A merge that stopped at conflicts: its files, both versions, and what becomes of them.

use std::{
    cell::RefCell,
    collections::HashMap,
    path::PathBuf,
    rc::{Rc, Weak},
};

use gtk::prelude::*;

use self::panes::Side;
use super::{
    Git, LIST_WIDTH,
    diff::LEAST_WIDTH,
    discard::to_trash,
    history::short_id,
    messages::{Message, Tone},
    on_click,
    parts::{
        action, button, clear, filling, label, letter, mark_selected, room, split, strip, title,
    },
};
use crate::{
    assets::icons,
    i18n::{self, tr},
    services::git::{Choice, ConflictFile, Conflicted, Denied, Look, Merging, Version},
    ui::{
        accessibility,
        controls::{ModalTone, message_dialog_layout},
        latest::Latest,
        paged::{Pager, ROWS},
        projects::dialogs::present,
        settings::WrapRow,
    },
    util::{DateDisplay, modified_date_for_seconds},
};

mod edit;
mod pane;
mod panes;

type Kept = HashMap<PathBuf, (Conflicted, Vec<Choice>)>;

/// The file on screen, and what was chosen for each of its conflicts so far.
struct Open {
    path: PathBuf,
    conflicted: Conflicted,
    choices: Vec<Choice>,
    index: usize,
}

pub(super) struct Conflicts {
    weak: Weak<Self>,
    pub(super) widget: gtk::Box,
    git: Weak<Git>,
    title: gtk::Label,
    left: gtk::Label,
    complete: gtk::Button,
    surface: WrapRow,
    summary: gtk::Label,
    rows: gtk::Box,
    pager: Rc<Pager>,
    /// Takes one version of the whole file.
    whole: gtk::Box,
    head: gtk::Box,
    note: gtk::Label,
    sides: WrapRow,
    mine: pane::Pane,
    theirs: pane::Pane,
    result: pane::Pane,
    merging: RefCell<Option<Merging>>,
    selected: RefCell<Option<PathBuf>>,
    open: RefCell<Option<Open>>,
    /// Choices in files that still have open conflicts. They are written once all are made.
    kept: RefCell<Kept>,
    reading: Latest,
    reading_file: Latest,
}

impl Conflicts {
    pub(super) fn new(git: &Weak<Git>) -> Rc<Self> {
        let view = Rc::new_cyclic(|weak: &Weak<Self>| Self {
            weak: weak.clone(),
            widget: gtk::Box::new(gtk::Orientation::Vertical, 12),
            git: git.clone(),
            title: label("", "git-strong"),
            left: label("", "git-quiet"),
            complete: button("Complete merge"),
            surface: WrapRow::new(0).with_equal_heights(),
            summary: filling("", "git-quiet"),
            rows: gtk::Box::new(gtk::Orientation::Vertical, 0),
            pager: Pager::new(ROWS, false),
            whole: gtk::Box::new(gtk::Orientation::Vertical, 8),
            head: strip("head"),
            note: label("", "git-quiet"),
            sides: WrapRow::new(0).with_equal_heights(),
            mine: pane::Pane::new(git, "Mine", "mine"),
            theirs: pane::Pane::new(git, "Theirs", "theirs"),
            result: pane::Pane::new(git, "Result", "result"),
            merging: RefCell::default(),
            selected: RefCell::default(),
            open: RefCell::default(),
            kept: RefCell::default(),
            reading: Latest::default(),
            reading_file: Latest::default(),
        });
        view.widget.append(&view.banner());
        view.surface.add_css_class("git-surface");
        view.surface.set_overflow(gtk::Overflow::Hidden);
        view.surface.append(&view.list());
        view.surface.append(&view.panes());
        view.widget.append(&view.surface);
        view.follow();
        view
    }

    fn banner(&self) -> gtk::Box {
        let banner = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        banner.add_css_class("git-notice");
        banner.add_css_class("conflict");
        let icon = gtk::Image::from_icon_name(icons::SCAN_ATTENTION);
        icon.add_css_class("git-mark");
        for label in [&self.title, &self.left] {
            label.set_wrap(true);
            label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        }
        self.left.set_hexpand(true);
        let cancel = button("Cancel merge");
        on_click(&cancel, &self.git, ask_cancel);
        banner.append(&icon);
        banner.append(&self.title);
        banner.append(&self.left);
        banner.append(&cancel);
        banner.append(&self.complete);
        banner
    }

    fn list(&self) -> gtk::Box {
        let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
        list.add_css_class("git-left");
        list.set_width_request(LIST_WIDTH);
        let head = strip("head");
        head.append(&self.summary);
        list.append(&head);
        list.append(&self.rows);
        self.pager.widget.add_css_class("git-pager");
        list.append(&self.pager.widget);
        let room = gtk::Box::new(gtk::Orientation::Vertical, 0);
        room.set_vexpand(true);
        list.append(&room);
        self.whole.add_css_class("git-form");
        let text = tr("Choose one version for the whole file");
        self.whole.append(&label(&text, "git-quiet"));
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        for (name, version) in [("Use mine", Version::Mine), ("Use theirs", Version::Theirs)] {
            let button = button(name);
            self.on_file(&button, move |git, path| {
                git.act(
                    move |changer| changer.take(&path, version, to_trash),
                    |_, ()| {},
                );
            });
            buttons.append(&button);
        }
        self.whole.append(&buttons);
        list.append(&self.whole);
        list
    }

    fn panes(&self) -> gtk::Box {
        let panes = gtk::Box::new(gtk::Orientation::Vertical, 0);
        panes.set_hexpand(true);
        panes.set_width_request(LEAST_WIDTH);
        self.note.add_css_class("git-note");
        self.mine.widget.add_css_class("git-left");
        self.sides.append(&self.mine.widget);
        self.sides.append(&self.theirs.widget);
        panes.append(&self.head);
        panes.append(&self.note);
        panes.append(&self.sides);
        panes.append(&self.result.widget);
        panes
    }

    fn follow(&self) {
        on_click(&self.complete, &self.git, complete);
        let weak = self.weak.clone();
        self.pager.connect_turned(move || {
            if let Some(view) = weak.upgrade() {
                view.draw_files();
            }
        });
        for (pane, name, choice) in [
            (&self.mine, "Use mine", Choice::Mine),
            (&self.theirs, "Use theirs", Choice::Theirs),
            (&self.result, "Use both", Choice::Both),
        ] {
            let button = pane.add_button(name);
            self.on_view(&button, move |view, git| view.choose(git, choice.clone()));
        }
        let edit = self.result.add_button("Edit");
        self.on_view(&edit, edit::ask);
    }

    fn on_view(&self, button: &gtk::Button, run: impl Fn(&Self, &Git) + 'static) {
        let weak = self.weak.clone();
        on_click(button, &self.git, move |git| {
            if let Some(view) = weak.upgrade() {
                run(&view, git);
            }
        });
    }

    fn on_file(&self, button: &gtk::Button, run: impl Fn(&Git, PathBuf) + 'static) {
        self.on_view(button, move |view, git| {
            let selected = view.selected.borrow().clone();
            if let Some(path) = selected {
                run(git, path);
            }
        });
    }

    pub(super) fn forget(&self) {
        self.reading.cancel();
        self.reading_file.cancel();
        self.merging.take();
        self.selected.take();
        self.open.take();
        self.kept.take();
        self.widget.set_visible(false);
    }

    pub(super) fn read(&self, git: &Git) {
        let weak = self.weak.clone();
        git.look_into(
            &self.reading,
            |changer| changer.merging(),
            move |git, merging| {
                if let Some(view) = weak.upgrade() {
                    view.show(git, merging);
                }
            },
        );
    }

    fn show(&self, git: &Git, merging: Merging) {
        let files = &merging.files;
        let selected = self.selected.borrow().clone();
        let place = files
            .iter()
            .position(|(file, _)| Some(&file.path) == selected.as_ref());
        self.pager.set_total(files.len());
        if place.is_none() {
            let unsolved = files.iter().position(|(file, _)| !file.solved);
            let first = unsolved.unwrap_or(0);
            self.pager.go_to(first);
            let path = files.get(first).map(|(file, _)| file.path.clone());
            self.selected.replace(path);
        }
        self.surface.set_visible(!files.is_empty());
        self.merging.replace(Some(merging));
        self.draw_banner(git);
        self.draw_files();
        self.read_file(git);
    }

    fn draw_banner(&self, git: &Git) {
        let merging = self.merging.borrow();
        let (Some(merging), Some(look)) = (merging.as_ref(), git.seen()) else {
            return;
        };
        let mine = look.branch.clone().unwrap_or_else(|| tr("Not on a branch"));
        self.title.set_text(&rust_i18n::t!(
            "Merging %{theirs} into %{mine}",
            theirs = name_of(&look, &merging.theirs.id),
            mine = &mine
        ));
        let left = merging
            .files
            .iter()
            .filter(|(file, _)| !file.solved)
            .count();
        let files = i18n::count("files", merging.files.len());
        self.left.set_text(&if left == 0 {
            tr("All conflicts are resolved.")
        } else {
            rust_i18n::t!(
                "Still with conflicts: %{left} of %{files}.",
                left = left,
                files = &files
            )
            .into_owned()
        });
        self.complete.set_sensitive(left == 0);
        self.summary
            .set_text(&rust_i18n::t!("With conflicts: %{files}", files = &files));
        let written = |seconds| modified_date_for_seconds(seconds, DateDisplay::Preferred);
        let mine_at = look.last.as_ref().map(|last| written(last.written));
        self.mine
            .say(&i18n::list([mine].into_iter().chain(mine_at)));
        let theirs = &merging.theirs;
        self.theirs.say(&i18n::list([
            theirs.author.clone(),
            written(theirs.written),
        ]));
    }

    fn draw_files(&self) {
        clear(&self.rows);
        let merging = self.merging.borrow();
        let Some(merging) = merging.as_ref() else {
            return;
        };
        for index in self.pager.range() {
            let Some((file, left)) = merging.files.get(index) else {
                break;
            };
            self.rows.append(&self.row(file, *left));
        }
    }

    fn row(&self, file: &ConflictFile, left: Option<usize>) -> gtk::Button {
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 9);
        let (icon, class) = if file.solved {
            (icons::SCAN_CLEAN, "git-added")
        } else {
            (icons::SCAN_ATTENTION, "git-conflict")
        };
        let icon = gtk::Image::from_icon_name(icon);
        icon.add_css_class(class);
        content.append(&icon);
        let (name, folder) = split(&file.path);
        let name = label(&name, "");
        name.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        name.set_max_width_chars(24);
        content.append(&name);
        content.append(&filling(&folder, "git-quiet"));
        let state = label(&self.state_of(file, left), "git-small");
        state.add_css_class(class);
        content.append(&state);
        let row = gtk::Button::builder()
            .child(&content)
            .has_frame(false)
            .build();
        row.add_css_class("git-row-main");
        row.add_css_class("git-commit");
        if self.selected.borrow().as_ref() == Some(&file.path) {
            row.add_css_class("selected");
        }
        let spoken = i18n::list([
            file.path.to_string_lossy().into_owned(),
            state.text().into(),
        ]);
        accessibility::set_label(&row, &spoken);
        let path = file.path.clone();
        self.on_view(&row, move |view, git| {
            view.selected.replace(Some(path.clone()));
            view.mark_file();
            view.read_file(git);
        });
        row
    }

    fn mark_file(&self) {
        let (merging, selected) = (self.merging.borrow(), self.selected.borrow());
        let mut files = merging.iter().flat_map(|merging| &merging.files);
        let place = files.position(|(file, _)| Some(&file.path) == selected.as_ref());
        mark_selected(&self.rows, self.pager.range().start, place);
    }

    fn state_of(&self, file: &ConflictFile, left: Option<usize>) -> String {
        if file.solved {
            return tr("Resolved");
        }
        let kept = self.kept.borrow();
        let open = kept
            .get(&file.path)
            .map(|(_, choices)| choices.iter().filter(|c| **c == Choice::Open).count());
        match open.or(left) {
            Some(left) => rust_i18n::t!("Left: %{count}", count = left).into_owned(),
            None => tr("Choose one"),
        }
    }

    fn file(&self) -> Option<ConflictFile> {
        let (merging, selected) = (self.merging.borrow(), self.selected.borrow());
        let mut files = merging.as_ref()?.files.iter();
        let found = files.find(|(file, _)| Some(&file.path) == selected.as_ref());
        found.map(|(file, _)| file.clone())
    }

    fn read_file(&self, git: &Git) {
        self.reading_file.cancel();
        let file = self.file();
        self.whole
            .set_visible(file.as_ref().is_some_and(|file| !file.solved));
        let Some(file) = file else {
            return;
        };
        if file.solved {
            self.say(&file, "This file is resolved");
            self.offer("Undo", |git, path| {
                git.act(move |changer| changer.reopen(&path, to_trash), |_, ()| {});
            });
            return;
        }
        if !file.mine {
            self.say(&file, "Your version deleted this file");
            return;
        }
        if !file.theirs {
            self.say(&file, "Their version deleted this file");
            return;
        }
        let (weak, path) = (self.weak.clone(), file.path.clone());
        git.look_into(
            &self.reading_file,
            move |changer| match changer.conflicts_in(&path) {
                Err(Denied::WholeFileOnly) => Ok(None),
                found => found.map(Some),
            },
            move |_, found| {
                let Some(view) = weak.upgrade() else {
                    return;
                };
                match found {
                    None => view.say(&file, "This file cannot be compared line by line"),
                    Some(found) if found.count() == 0 => {
                        view.say(&file, "No conflicts are left in this file");
                        view.offer("Mark as resolved", |git, path| {
                            git.act(move |changer| changer.mark_solved(&path), |_, ()| {});
                        });
                    }
                    Some(found) => view.open_file(&file, found),
                }
            },
        );
    }

    /// Shows `note` instead of the two versions.
    fn say(&self, file: &ConflictFile, note: &str) {
        self.open.take();
        self.kept.borrow_mut().remove(&file.path);
        self.draw_head(file);
        self.note.set_text(&tr(note));
        self.show_panes(false);
    }

    fn offer(&self, name: &str, run: impl Fn(&Git, PathBuf) + 'static) {
        let button = action(name);
        self.on_file(&button, run);
        self.head.append(&button);
    }

    fn open_file(&self, file: &ConflictFile, conflicted: Conflicted) {
        let kept = self.kept.borrow().get(&file.path).cloned();
        let choices = kept
            .filter(|(before, _)| *before == conflicted)
            .map_or_else(
                || vec![Choice::Open; conflicted.count()],
                |(_, choices)| choices,
            );
        let before = self.open.borrow().as_ref().map(|open| {
            let is_same = open.path == file.path && open.conflicted == conflicted;
            is_same.then_some(open.index)
        });
        let first = choices.iter().position(|choice| *choice == Choice::Open);
        let index = before.flatten().or(first).unwrap_or(0);
        self.open.replace(Some(Open {
            path: file.path.clone(),
            conflicted,
            choices,
            index,
        }));
        self.show_panes(true);
        self.draw_head(file);
        self.draw_conflict();
    }

    fn show_panes(&self, shown: bool) {
        self.note.set_visible(!shown);
        self.sides.set_visible(shown);
        self.result.widget.set_visible(shown);
    }

    fn draw_head(&self, file: &ConflictFile) {
        clear(&self.head);
        self.head.append(&letter(None));
        self.head.append(&title(&file.path));
        if let Some(open) = self.open.borrow().as_ref() {
            let count = open.choices.len();
            let place = rust_i18n::t!(
                "Conflict %{number} of %{count}",
                number = open.index + 1,
                count = count
            );
            self.head.append(&label(&place, "git-quiet"));
        }
        self.head.append(&room());
        if let Some(open) = self.open.borrow().as_ref() {
            let count = open.choices.len();
            for (name, to) in [
                ("Previous", open.index.checked_sub(1)),
                ("Next", Some(open.index + 1).filter(|next| *next < count)),
            ] {
                let turn = button(name);
                turn.set_sensitive(to.is_some());
                self.on_view(&turn, move |view, _| view.turn_to(to));
                self.head.append(&turn);
            }
        }
        // Only a file that one side deleted can be gone once it is resolved.
        if !file.solved || (file.mine && file.theirs) {
            self.offer("Open file", |git, path| git.open_file(&path));
        }
    }

    fn turn_to(&self, index: Option<usize>) {
        if let (Some(open), Some(index)) = (self.open.borrow_mut().as_mut(), index) {
            open.index = index;
        }
        if let Some(file) = self.file() {
            self.draw_head(&file);
        }
        self.draw_conflict();
    }

    fn draw_conflict(&self) {
        let open = self.open.borrow();
        let Some(open) = open.as_ref() else {
            return;
        };
        for (pane, side) in [
            (&self.mine, Side::Mine),
            (&self.theirs, Side::Theirs),
            (&self.result, Side::Result),
        ] {
            let rows = panes::rows(&open.conflicted, &open.choices, open.index, side);
            pane.show(rows, &open.path);
        }
        self.result.say(&tr(match open.choices.get(open.index) {
            None | Some(Choice::Open) => "Nothing chosen yet",
            Some(Choice::Mine) => "Using mine",
            Some(Choice::Theirs) => "Using theirs",
            Some(Choice::Both) => "Using both",
            Some(Choice::Own(_)) => "Edited",
        }));
    }

    /// Writes the file once every conflict has a choice.
    fn choose(&self, git: &Git, choice: Choice) {
        let made = self.open.borrow_mut().as_mut().and_then(|open| {
            *open.choices.get_mut(open.index)? = choice;
            Some((
                open.path.clone(),
                open.conflicted.clone(),
                open.choices.clone(),
            ))
        });
        let Some((path, conflicted, choices)) = made else {
            return;
        };
        self.draw_conflict();
        if choices.contains(&Choice::Open) {
            let kept = (conflicted, choices);
            self.kept.borrow_mut().insert(path, kept);
            self.draw_files();
            return;
        }
        self.kept.borrow_mut().remove(&path);
        git.act(
            move |changer| changer.solve(&path, &conflicted, &choices),
            |_, ()| {},
        );
    }
}

/// The branch at the commit that comes in, or the start of its number.
fn name_of(look: &Look, id: &str) -> String {
    let upstream = look.current().and_then(|branch| branch.upstream.as_ref());
    let mut there = look.branches.iter().filter(|branch| branch.id == id);
    let followed = there
        .clone()
        .find(|branch| upstream.is_some_and(|upstream| upstream.name == branch.name));
    let branch = followed.or_else(|| there.next());
    branch.map_or_else(|| short_id(id).to_owned(), |branch| branch.name.clone())
}

fn complete(git: &Git) {
    let Some(seen) = git.seen().and_then(|look| look.head.clone()) else {
        return;
    };
    git.act(
        move |changer| changer.complete_merge(&seen),
        |git, _| {
            let message = Message::new(Tone::Done, "Merged", "");
            git.notice.show(&message, None);
        },
    );
}

fn ask_cancel(git: &Git) {
    let layout = message_dialog_layout(
        icons::GIT_BRANCH,
        &tr("Cancel this merge?"),
        &tr("What you resolved so far is lost. Your branch goes back to how it was before."),
        &tr("Cancel merge"),
        ModalTone::Danger,
    );
    layout.cancel.set_label(&tr("Keep merging"));
    let Some(close) = present(&git.widget, &layout) else {
        return;
    };
    let git = git.weak.clone();
    layout.confirm.connect_clicked(move |_| {
        close();
        if let Some(git) = git.upgrade() {
            git.act(
                |changer| changer.cancel_merge(),
                |git, ()| git.notice.hide(),
            );
        }
    });
}

#[cfg(test)]
mod tests;
