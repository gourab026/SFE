// SPDX-License-Identifier: MIT

//! One commit with its files and their changes. It fills the page when there is
//! nothing to commit, and lies below the history.

use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    rc::{Rc, Weak},
};

use gtk::prelude::*;

use super::{
    Git, LIST_WIDTH, branches,
    diff::{LEAST_HEIGHT, LEAST_WIDTH, MOST_LINES, Rows, rows_of},
    discard::to_trash,
    history::short_id,
    on_click,
    parts::{
        action, button, clear, counts, file_content, file_name, filling, label, letter, strip,
    },
};
use crate::{
    assets::icons,
    i18n::tr,
    services::git::{Change, CommittedFile, Diff, HistoryEntry},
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

struct Shown {
    entry: HistoryEntry,
    files: Vec<CommittedFile>,
    selected: usize,
}

pub(super) struct CommitView {
    weak: Weak<Self>,
    pub(super) widget: WrapRow,
    git: Weak<Git>,
    title: gtk::Label,
    about: gtk::Label,
    id: gtk::Label,
    rows: gtk::Box,
    pager: Rc<Pager>,
    undo: gtk::Button,
    revert: gtk::Button,
    head: gtk::Box,
    note: gtk::Label,
    lines: Rows,
    scroll: gtk::ScrolledWindow,
    shown: RefCell<Option<Shown>>,
    can_undo: Cell<bool>,
    reading: Latest,
    reading_diff: Latest,
}

impl CommitView {
    /// `is_clean` heads the page that has nothing else to show.
    pub(super) fn new(git: &Weak<Git>, is_clean: bool) -> Rc<Self> {
        let view = Rc::new_cyclic(|weak: &Weak<Self>| {
            let lines = Rows::new(git, false);
            let scroll = gtk::ScrolledWindow::builder()
                .child(&lines.list)
                .vexpand(true)
                .min_content_height(LEAST_HEIGHT)
                .build();
            let id = label("", "git-small");
            id.add_css_class("git-moved");
            Self {
                weak: weak.clone(),
                widget: WrapRow::new(0).with_equal_heights(),
                git: git.clone(),
                title: filling("", if is_clean { "" } else { "git-strong" }),
                about: filling("", "git-quiet"),
                id,
                rows: gtk::Box::new(gtk::Orientation::Vertical, 0),
                pager: Pager::new(ROWS, false),
                undo: button("Undo commit"),
                revert: button("Revert commit"),
                head: strip("head"),
                note: label("", "git-quiet"),
                lines,
                scroll,
                shown: RefCell::default(),
                can_undo: Cell::default(),
                reading: Latest::default(),
                reading_diff: Latest::default(),
            }
        });
        view.widget.add_css_class("git-surface");
        view.widget.set_overflow(gtk::Overflow::Hidden);
        view.widget.set_visible(false);
        view.widget.append(&view.left(is_clean));
        view.widget.append(&view.right());
        view.follow();
        view
    }

    fn left(&self, is_clean: bool) -> gtk::Box {
        let left = gtk::Box::new(gtk::Orientation::Vertical, 0);
        left.add_css_class("git-left");
        left.set_width_request(LIST_WIDTH);
        if is_clean {
            let clean = strip("head");
            let check = gtk::Image::from_icon_name(icons::SCAN_CLEAN);
            check.add_css_class("git-added");
            clean.append(&check);
            clean.append(&label(&tr("No changes to commit"), "git-strong"));
            left.append(&clean);
        }
        let about = strip("about");
        about.append(&self.about);
        about.append(&self.id);
        let title = strip("title");
        title.append(&self.title);
        left.append(&title);
        left.append(&about);
        self.pager.widget.add_css_class("git-pager");
        left.append(&self.rows);
        left.append(&self.pager.widget);
        let room = gtk::Box::new(gtk::Orientation::Vertical, 0);
        room.set_vexpand(true);
        left.append(&room);
        let foot = strip("foot");
        foot.append(&self.undo);
        foot.append(&self.revert);
        let branch = button("New branch here…");
        foot.append(&branch);
        self.on_entry(&branch, |git, entry| {
            branches::create_at(git, entry.id.clone());
        });
        left.append(&foot);
        left
    }

    fn right(&self) -> gtk::Box {
        let right = gtk::Box::new(gtk::Orientation::Vertical, 0);
        right.add_css_class("git-diff");
        right.set_hexpand(true);
        right.set_width_request(LEAST_WIDTH);
        self.note.add_css_class("git-note");
        right.append(&self.head);
        right.append(&self.note);
        right.append(&self.scroll);
        right
    }

    fn follow(&self) {
        on_click(&self.undo, &self.git, |git| git.commit.undo(git));
        self.on_entry(&self.revert, |git, entry| {
            let Some(seen) = git.seen().and_then(|look| look.head.clone()) else {
                return;
            };
            let id = entry.id.clone();
            git.act(
                move |changer| changer.revert(&id, &seen),
                |git, _| git.notice.hide(),
            );
        });
        let weak = self.weak.clone();
        self.pager.connect_turned(move || {
            if let Some(view) = weak.upgrade() {
                view.draw_files();
            }
        });
    }

    fn on_entry(&self, button: &gtk::Button, run: impl Fn(&Git, &HistoryEntry) + 'static) {
        let weak = self.weak.clone();
        on_click(button, &self.git, move |git| {
            let entry = weak.upgrade().and_then(|view| {
                let shown = view.shown.borrow();
                shown.as_ref().map(|shown| shown.entry.clone())
            });
            if let Some(entry) = entry {
                run(git, &entry);
            }
        });
    }

    pub(super) fn show(&self, git: &Git, entry: Option<&HistoryEntry>) {
        self.widget.set_visible(entry.is_some());
        let Some(entry) = entry else {
            self.reading.cancel();
            self.reading_diff.cancel();
            self.shown.take();
            return;
        };
        let look = git.seen();
        let is_last = look.as_ref().and_then(|look| look.head.as_ref()) == Some(&entry.id);
        let is_free = look.is_some_and(|look| !look.last_sent && look.unfinished.is_none());
        let is_merge = entry.parents.len() > 1;
        self.can_undo.set(is_last && is_free && !is_merge);
        self.undo.set_visible(self.can_undo.get());
        self.revert.set_visible(!self.can_undo.get() && !is_merge);
        let is_shown = self
            .shown
            .borrow()
            .as_ref()
            .is_some_and(|shown| shown.entry.id == entry.id && !shown.files.is_empty());
        if is_shown {
            return;
        }
        // The buttons act on this commit from now on, not once its files are read.
        self.shown.replace(Some(Shown {
            entry: entry.clone(),
            files: Vec::new(),
            selected: 0,
        }));
        self.title.set_text(&entry.subject);
        let date = modified_date_for_seconds(entry.written, DateDisplay::WithTime);
        self.about
            .set_text(&crate::i18n::list([entry.author.clone(), date]));
        self.id.set_text(short_id(&entry.id));
        self.read(git, entry.clone());
    }

    fn read(&self, git: &Git, entry: HistoryEntry) {
        let (weak, id) = (self.weak.clone(), entry.id.clone());
        git.look_into(
            &self.reading,
            move |changer| changer.committed_files(&id),
            move |git, files| {
                let Some(view) = weak.upgrade() else {
                    return;
                };
                // In the history of a file, that file is the one to look at.
                let wanted = files
                    .iter()
                    .position(|file| Some(&file.path) == entry.path.as_ref());
                let selected = wanted.unwrap_or(0);
                view.pager.set_total(files.len());
                view.pager.go_to(selected);
                view.shown.replace(Some(Shown {
                    entry,
                    files,
                    selected,
                }));
                view.draw_files();
                view.show_file(git);
            },
        );
    }

    fn draw_files(&self) {
        clear(&self.rows);
        let shown = self.shown.borrow();
        let Some(shown) = shown.as_ref() else {
            return;
        };
        for index in self.pager.range() {
            let Some(file) = shown.files.get(index) else {
                break;
            };
            let row = gtk::Button::builder()
                .child(&file_content(Some(file.change), &file.path, file.count))
                .has_frame(false)
                .build();
            row.add_css_class("git-row-main");
            row.add_css_class("git-commit");
            if index == shown.selected {
                row.add_css_class("selected");
            }
            accessibility::set_label(&row, &file_name(Some(file.change), &file.path));
            let weak = self.weak.clone();
            on_click(&row, &self.git, move |git| {
                if let Some(view) = weak.upgrade() {
                    view.select(git, index);
                }
            });
            self.rows.append(&row);
        }
    }

    fn select(&self, git: &Git, index: usize) {
        // The rows of the commit before stay until those of this one are read.
        match self.shown.borrow_mut().as_mut() {
            Some(shown) if index < shown.files.len() => shown.selected = index,
            _ => return,
        }
        let first = self.pager.range().start;
        let rows = self.rows.observe_children();
        for number in 0..rows.n_items() {
            let row = rows.item(number).and_downcast::<gtk::Widget>();
            let is_selected = first + number as usize == index;
            match row {
                Some(row) if is_selected => row.add_css_class("selected"),
                Some(row) => row.remove_css_class("selected"),
                None => {}
            }
        }
        self.show_file(git);
    }

    fn show_file(&self, git: &Git) {
        clear(&self.head);
        let found = self.shown.borrow().as_ref().and_then(|shown| {
            let file = shown.files.get(shown.selected)?;
            Some((shown.entry.id.clone(), file.clone()))
        });
        self.head.set_visible(found.is_some());
        let Some((commit, file)) = found else {
            // Such as a merge that changed nothing itself.
            self.reading_diff.cancel();
            self.show_lines(&Diff::default(), "This commit changed no files");
            return;
        };
        self.draw_head(&commit, &file);
        let weak = self.weak.clone();
        git.look_into(
            &self.reading_diff,
            move |changer| changer.committed_diff(&commit, &file),
            move |_, diff| {
                if let Some(view) = weak.upgrade() {
                    view.show_lines(&diff, note_for(&diff));
                }
            },
        );
    }

    fn draw_head(&self, commit: &str, file: &CommittedFile) {
        self.head.append(&letter(Some(file.change)));
        let path = filling(&file.path.to_string_lossy(), "git-strong");
        path.set_ellipsize(gtk::pango::EllipsizeMode::Start);
        self.head.append(&path);
        self.head.append(&counts(file.count));
        let history = action("File history");
        let path = file.path.clone();
        on_click(&history, &self.git, move |git| git.show_history_of(&path));
        self.head.append(&history);
        if file.change != Change::Deleted {
            let restore = action("Restore this version…");
            let (commit, path) = (commit.to_owned(), file.path.clone());
            on_click(&restore, &self.git, move |git| {
                ask_restore(git, commit.clone(), path.clone());
            });
            self.head.append(&restore);
        }
    }

    fn show_lines(&self, diff: &Diff, note: &str) {
        self.note.set_visible(!note.is_empty());
        if !note.is_empty() {
            self.note.set_text(&tr(note));
        }
        self.lines.show(rows_of(diff));
        self.scroll.set_visible(!diff.hunks.is_empty());
        self.scroll.vadjustment().set_value(0.0);
        self.scroll.hadjustment().set_value(0.0);
    }
}

fn note_for(diff: &Diff) -> &'static str {
    let lines: usize = diff.hunks.iter().map(|hunk| hunk.lines.len()).sum();
    if diff.binary {
        "This file has no lines to show"
    } else if diff.hunks.is_empty() {
        "Only its name or its permissions changed"
    } else if lines > MOST_LINES {
        "Only the first 20,000 lines of the comparison are shown."
    } else {
        ""
    }
}

fn ask_restore(git: &Git, commit: String, path: PathBuf) {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let title = rust_i18n::t!("Restore this version of “%{name}”?", name = name);
    let layout = message_dialog_layout(
        icons::GIT_COMMIT,
        &title,
        &tr("The file as it is now goes to the Trash first."),
        &tr("Restore"),
        ModalTone::Accent,
    );
    let Some(close) = present(&git.widget, &layout) else {
        return;
    };
    let git = git.weak.clone();
    layout.confirm.connect_clicked(move |_| {
        close();
        if let Some(git) = git.upgrade() {
            let (commit, path) = (commit.clone(), path.clone());
            git.act(
                move |changer| changer.restore_version(&commit, &path, to_trash),
                |git, ()| git.show_changes(),
            );
        }
    });
}
