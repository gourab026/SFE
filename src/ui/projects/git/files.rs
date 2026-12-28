// SPDX-License-Identifier: MIT

//! The changed files, with a tick for what the next commit takes.

use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
    rc::{Rc, Weak},
};

use gtk::prelude::*;

use super::{
    Git, discard, on_click,
    parts::{action, change_of, clear, file_content, file_name, filling, strip},
};
use crate::{
    i18n::{self, tr},
    services::git::{ChangedFile, Look},
    ui::{
        accessibility,
        controls::form_check_button,
        paged::{Pager, ROWS},
    },
};

/// How much of something the next commit takes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Ticked {
    None,
    Some,
    All,
}

impl Ticked {
    pub(super) fn of(ticks: impl IntoIterator<Item = bool>) -> Self {
        let mut found = [false, false];
        for ticked in ticks {
            found[usize::from(ticked)] = true;
        }
        match found {
            [_, false] => Self::None,
            [false, true] => Self::All,
            [true, true] => Self::Some,
        }
    }

    fn file(file: &ChangedFile) -> Self {
        match (file.ticked.is_some(), file.unticked.is_some()) {
            (false, _) => Self::None,
            (true, true) => Self::Some,
            (true, false) => Self::All,
        }
    }

    pub(super) fn show_on(self, check: &gtk::CheckButton) {
        check.set_active(self == Self::All);
        check.set_inconsistent(self == Self::Some);
    }
}

pub(super) struct Files {
    pub(super) widget: gtk::Box,
    git: Weak<Git>,
    all: gtk::CheckButton,
    summary: gtk::Label,
    discard: gtk::Button,
    rows: gtk::Box,
    pager: Rc<Pager>,
    look: RefCell<Option<Rc<Look>>>,
    selected: RefCell<Option<PathBuf>>,
    /// The ticks are being set to what Git says, not by the user.
    showing: Cell<bool>,
}

impl Files {
    pub(super) fn new(git: &Weak<Git>) -> Self {
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let head = strip("head");
        let all = form_check_button("");
        accessibility::set_label(&all, &tr("Select all files"));
        let summary = filling("", "git-quiet");
        let discard = action("Discard…");
        head.append(&all);
        head.append(&summary);
        head.append(&discard);
        let rows = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let pager = Pager::new(ROWS, false);
        pager.widget.add_css_class("git-pager");
        widget.append(&head);
        widget.append(&rows);
        widget.append(&pager.widget);
        on_click(&discard, git, |git| {
            let files = git.files.left_out();
            discard::ask(git, files);
        });
        let weak = git.clone();
        all.connect_toggled(move |_| {
            if let Some(git) = weak.upgrade() {
                git.files.toggle_all(&git);
            }
        });
        let weak = git.clone();
        pager.connect_turned(move || {
            if let Some(git) = weak.upgrade() {
                git.files.draw();
            }
        });
        Self {
            widget,
            git: git.clone(),
            all,
            summary,
            discard,
            rows,
            pager,
            look: RefCell::default(),
            selected: RefCell::default(),
            showing: Cell::default(),
        }
    }

    pub(super) fn show(&self, look: &Rc<Look>) {
        let files = &look.files;
        self.look.replace(Some(look.clone()));
        self.pager.set_total(files.len());
        let selected = self.selected.borrow().clone();
        let place = files
            .iter()
            .position(|file| Some(&file.path) == selected.as_ref());
        if place.is_none() {
            let next = files.get(self.pager.range().start);
            self.selected.replace(next.map(|file| file.path.clone()));
        }
        self.draw();
    }

    pub(super) fn selected(&self) -> Option<ChangedFile> {
        let (look, selected) = (self.look.borrow(), self.selected.borrow());
        let mut files = look.as_ref()?.files.iter();
        files
            .find(|file| Some(&file.path) == selected.as_ref())
            .cloned()
    }

    /// The changes the next commit does not take whole, or all when it takes every one.
    fn left_out(&self) -> Vec<ChangedFile> {
        let look = self.look.borrow();
        let files = look.as_ref().map(|look| look.files.as_slice());
        let usable = files
            .unwrap_or_default()
            .iter()
            .filter(|file| !file.conflict);
        let (whole, left): (Vec<_>, Vec<_>) = usable
            .cloned()
            .partition(|file| Ticked::file(file) == Ticked::All);
        if left.is_empty() { whole } else { left }
    }

    fn draw(&self) {
        self.showing.set(true);
        let focus = self.focused();
        clear(&self.rows);
        let look = self.look.borrow().clone();
        if let Some(look) = &look {
            self.draw_head(look);
            for file in &look.files[self.pager.range()] {
                self.rows.append(&self.row(look, file));
            }
        }
        self.showing.set(false);
        if let Some(widget) = focus.and_then(|(row, part)| part_of(&self.rows, row, part)) {
            widget.grab_focus();
        }
    }

    /// The row and the part of it that has the keyboard.
    fn focused(&self) -> Option<(u32, u32)> {
        let row = self.rows.focus_child()?;
        let part = row.focus_child()?;
        Some((place_of(&self.rows, &row)?, place_of(&row, &part)?))
    }

    fn draw_head(&self, look: &Look) {
        let files = &look.files;
        let taken = files.iter().filter(|file| file.ticked.is_some()).count();
        self.summary.set_text(&if files.is_empty() {
            tr("No changes to commit")
        } else {
            rust_i18n::t!(
                "%{selected} of %{files} selected",
                selected = taken,
                files = i18n::count("files", files.len())
            )
            .into_owned()
        });
        for widget in [
            self.all.upcast_ref::<gtk::Widget>(),
            self.discard.upcast_ref(),
        ] {
            widget.set_visible(!files.is_empty());
        }
        let ticks = files.iter().flat_map(|file| match Ticked::file(file) {
            Ticked::None => vec![false],
            Ticked::Some => vec![false, true],
            Ticked::All => vec![true],
        });
        Ticked::of(ticks).show_on(&self.all);
    }

    fn row(&self, look: &Look, file: &ChangedFile) -> gtk::Box {
        let change = change_of(file);
        let name = file_name(change, &file.path);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 9);
        row.add_css_class("git-row");
        if self.selected.borrow().as_ref() == Some(&file.path) {
            row.add_css_class("selected");
        }
        let check = form_check_button("");
        accessibility::set_label(&check, &name);
        check.set_sensitive(!file.conflict);
        Ticked::file(file).show_on(&check);
        let count = look.counts.get(&file.path).copied();
        let main = gtk::Button::builder()
            .child(&file_content(change, &file.path, count))
            .has_frame(false)
            .hexpand(true)
            .build();
        main.add_css_class("git-row-main");
        accessibility::set_label(&main, &name);
        self.follow_row(&check, &main, file);
        row.append(&check);
        row.append(&main);
        row
    }

    fn follow_row(&self, check: &gtk::CheckButton, main: &gtk::Button, file: &ChangedFile) {
        let (weak, changed) = (self.git.clone(), file.clone());
        check.connect_toggled(move |_| {
            if let Some(git) = weak.upgrade() {
                let ticks = Ticked::file(&changed) != Ticked::All;
                git.files.set_ticked(&git, vec![changed.clone()], ticks);
            }
        });
        let path = file.path.clone();
        on_click(main, &self.git, move |git| git.files.select(git, &path));
    }

    fn select(&self, git: &Git, path: &Path) {
        self.selected.replace(Some(path.to_owned()));
        let look = self.look.borrow().clone();
        let place = look.and_then(|look| look.files.iter().position(|file| file.path == path));
        let mut row = self.rows.first_child();
        let mut index = self.pager.range().start;
        while let Some(shown) = row {
            if Some(index) == place {
                shown.add_css_class("selected");
            } else {
                shown.remove_css_class("selected");
            }
            row = shown.next_sibling();
            index += 1;
        }
        git.show_file();
    }

    fn toggle_all(&self, git: &Git) {
        let look = self.look.borrow().clone();
        let Some(look) = look else {
            return;
        };
        let files = look.files.iter().filter(|file| !file.conflict);
        let (whole, rest): (Vec<_>, Vec<_>) = files
            .cloned()
            .partition(|file| Ticked::file(file) == Ticked::All);
        if rest.is_empty() {
            self.set_ticked(git, whole, false);
        } else {
            self.set_ticked(git, rest, true);
        }
    }

    fn set_ticked(&self, git: &Git, files: Vec<ChangedFile>, ticked: bool) {
        if self.showing.get() || files.is_empty() {
            return;
        }
        git.act(
            move |changer| {
                let paths = files.iter().flat_map(|file| {
                    [Some(file.path.as_path()), file.from.as_deref()]
                        .into_iter()
                        .flatten()
                });
                let paths: Vec<&Path> = paths.collect();
                if ticked {
                    changer.tick(&paths)
                } else {
                    changer.untick(&paths)
                }
            },
            |_, ()| {},
        );
    }
}

fn place_of(parent: &impl IsA<gtk::Widget>, child: &gtk::Widget) -> Option<u32> {
    let children = parent.observe_children();
    (0..children.n_items()).find(|index| children.item(*index).as_ref() == Some(child.upcast_ref()))
}

fn part_of(rows: &gtk::Box, row: u32, part: u32) -> Option<gtk::Widget> {
    let row = rows.observe_children().item(row)?.downcast::<gtk::Widget>();
    let part = row.ok()?.observe_children().item(part)?;
    part.downcast().ok()
}

#[cfg(test)]
mod tests;
