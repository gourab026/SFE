// SPDX-License-Identifier: MIT

//! What changed inside one file. A tick beside a line says that the next commit
//! takes it.

use std::{
    cell::{Cell, RefCell},
    ops::Range,
    path::{Path, PathBuf},
    rc::Weak,
    sync::atomic::Ordering,
};

use gtk::{gio, glib, prelude::*};

use self::lines::Row;
pub(super) use self::{
    lines::{MOST_LINES, rows_of},
    list::Rows,
};
use super::{
    Git,
    discard::to_trash,
    files::Ticked,
    messages::{Message, Tone},
    on_click,
    parts::{action, change_of, clear, counts, filling, label, letter, strip},
};
use crate::{
    i18n::tr,
    services::git::{Approvals, Change, ChangedFile, Count, Denied, Picks},
    ui::latest::Latest,
};

mod lines;
mod list;

/// The narrowest and lowest a diff is of use.
pub(super) const LEAST_WIDTH: i32 = 420;
pub(super) const LEAST_HEIGHT: i32 = 360;

/// The file that shows.
struct Open {
    path: PathBuf,
    /// What Git last said.
    picks: Picks,
    /// The ticks on screen, which may still have to be saved.
    wanted: Option<Vec<bool>>,
}

pub(super) struct DiffView {
    pub(super) widget: gtk::Box,
    git: Weak<Git>,
    head: gtk::Box,
    note: gtk::Label,
    scroll: gtk::ScrolledWindow,
    rows: Rows,
    open: RefCell<Option<Open>>,
    reading: Latest,
    saving: Cell<bool>,
}

impl DiffView {
    pub(super) fn new(git: &Weak<Git>) -> Self {
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.add_css_class("git-diff");
        widget.set_hexpand(true);
        widget.set_width_request(LEAST_WIDTH);
        let head = strip("head");
        let note = label("", "git-quiet");
        note.add_css_class("git-note");
        note.set_wrap(true);
        let rows = Rows::new(git, true);
        let scroll = gtk::ScrolledWindow::builder()
            .child(&rows.list)
            .vexpand(true)
            .min_content_height(LEAST_HEIGHT)
            .build();
        widget.append(&head);
        widget.append(&note);
        widget.append(&scroll);
        Self {
            widget,
            git: git.clone(),
            head,
            note,
            scroll,
            rows,
            open: RefCell::default(),
            reading: Latest::default(),
            saving: Cell::default(),
        }
    }

    pub(super) fn show(&self, file: Option<&ChangedFile>, count: Option<Count>) {
        self.reading.cancel();
        self.head.set_visible(file.is_some());
        let Some(file) = file else {
            self.saving.set(false);
            self.say("");
            return;
        };
        self.show_head(file, count);
        if file.conflict {
            self.say("This file has conflicts");
        } else if file.path.as_os_str().as_encoded_bytes().ends_with(b"/") {
            self.say("A new folder. Select it to commit everything in it.");
        } else if !self.saving.get() {
            self.read(file.clone());
        }
    }

    fn show_head(&self, file: &ChangedFile, count: Option<Count>) {
        clear(&self.head);
        self.head.append(&letter(change_of(file)));
        let path = filling(&file.path.to_string_lossy(), "git-strong");
        path.set_ellipsize(gtk::pango::EllipsizeMode::Start);
        self.head.append(&path);
        self.head.append(&counts(count));
        let is_there = ![file.ticked, file.unticked].contains(&Some(Change::Deleted));
        let history = action("File history");
        let path = file.path.clone();
        on_click(&history, &self.git, move |git| git.show_history_of(&path));
        let is_new = [file.ticked, file.unticked].contains(&Some(Change::New));
        history.set_visible(!is_new);
        self.head.append(&history);
        if is_there {
            let open = action("Open file");
            let path = file.path.clone();
            on_click(&open, &self.git, move |git| git.open_file(&path));
            self.head.append(&open);
        }
    }

    /// Shows `text` instead of lines.
    fn say(&self, text: &str) {
        self.open.take();
        self.rows.show(Vec::new());
        self.scroll.set_visible(false);
        self.set_note(text);
    }

    fn set_note(&self, text: &str) {
        self.note.set_visible(!text.is_empty());
        if !text.is_empty() {
            self.note.set_text(&tr(text));
        }
    }

    fn read(&self, file: ChangedFile) {
        let Some(top) = self.git.upgrade().and_then(|git| git.top()) else {
            return;
        };
        let known = self.open.borrow().as_ref().and_then(|open| {
            let is_same = open.path == file.path;
            open.wanted.clone().filter(|_| is_same)
        });
        let cancel = self.reading.start();
        let weak = self.git.clone();
        glib::spawn_future_local(async move {
            let path = file.path.clone();
            let read = move || {
                let changer = Approvals::default().open(&top)?;
                changer.picks(&file, known.as_deref())
            };
            let picks = gio::spawn_blocking(read).await;
            let Some(git) = weak.upgrade() else {
                return;
            };
            if cancel.load(Ordering::Relaxed) || git.diff.saving.get() {
                return;
            }
            match picks.unwrap_or(Err(Denied::Unreadable)) {
                Ok(picks) => git.diff.show_picks(path, picks),
                Err(denied) => {
                    git.diff.say("");
                    git.show_denied(&denied);
                }
            }
        });
    }

    fn show_picks(&self, path: PathBuf, picks: Picks) {
        self.set_note(note_for(&picks));
        self.scroll.set_visible(true);
        let before = self.open.take();
        let is_same_file = before.as_ref().is_some_and(|open| open.path == path);
        let is_same = is_same_file
            && before
                .as_ref()
                .is_some_and(|open| open.picks.diff.has_lines_of(&picks.diff));
        // Its lines keep their place while only ticks change.
        let rows = (!is_same).then(|| rows_of(&picks.diff));
        self.open.replace(Some(Open {
            path,
            wanted: picks.ticked.clone(),
            picks,
        }));
        if let Some(rows) = rows {
            self.rows.show(rows);
        }
        if !is_same_file {
            self.scroll.vadjustment().set_value(0.0);
            self.scroll.hadjustment().set_value(0.0);
        }
        self.show_ticks();
    }

    /// How much of `covers` is ticked, or `None` where nothing can be.
    fn ticked(&self, covers: &Range<usize>) -> Option<Ticked> {
        let open = self.open.borrow();
        let wanted = open.as_ref()?.wanted.as_ref()?.get(covers.clone())?;
        (!wanted.is_empty()).then(|| Ticked::of(wanted.iter().copied()))
    }

    fn show_ticks(&self) {
        self.rows.show_ticks(|covers| self.ticked(covers));
    }

    fn toggle(&self, git: &Git, covers: &Range<usize>) {
        let Some(ticked) = self.ticked(covers) else {
            return;
        };
        if let Some(open) = self.open.borrow_mut().as_mut()
            && let Some(wanted) = open.wanted.as_mut()
        {
            wanted[covers.clone()].fill(ticked != Ticked::All);
        }
        self.show_ticks();
        self.save(git);
    }

    /// Saves the ticks on screen. Those made meanwhile follow at the end, all at once.
    fn save(&self, git: &Git) {
        let work = self.open.borrow().as_ref().and_then(|open| {
            let wanted = open.wanted.clone()?;
            let is_saved = open.picks.ticked.as_ref() == Some(&wanted);
            (!is_saved).then(|| (open.path.clone(), open.picks.clone(), wanted))
        });
        let Some((path, picks, wanted)) = work else {
            return;
        };
        if self.saving.replace(true) {
            return;
        }
        let (place, ticks) = (path.clone(), wanted.clone());
        git.act_or(
            move |changer| changer.pick_at(&place, &picks, &ticks),
            move |git, result| {
                git.diff.saving.set(false);
                match result {
                    Ok(()) => git.diff.saved(git, &path, wanted),
                    Err(denied) => {
                        git.diff.open.take();
                        git.show_denied(&denied);
                    }
                }
            },
        );
    }

    fn saved(&self, git: &Git, path: &Path, ticks: Vec<bool>) {
        if let Some(open) = self.open.borrow_mut().as_mut()
            && open.path == path
        {
            open.picks.ticked = Some(ticks);
        }
        self.save(git);
    }

    fn discard(&self, git: &Git, covers: &Range<usize>) {
        let work = self.open.borrow().as_ref().map(|open| {
            let mut lines = vec![false; open.picks.diff.choices()];
            if let Some(lines) = lines.get_mut(covers.clone()) {
                lines.fill(true);
            }
            (open.path.clone(), open.picks.clone(), lines)
        });
        let Some((path, picks, lines)) = work.filter(|_| !self.saving.get()) else {
            return;
        };
        git.act(
            move |changer| {
                let file = changer.changed_file(&path)?;
                changer.discard_lines(&file, &picks, &lines, to_trash)
            },
            |git, ()| {
                let text = "The file as it was is in the Trash";
                git.tell(&Message::new(Tone::Done, "Block discarded", text), None);
            },
        );
    }
}

fn note_for(picks: &Picks) -> &'static str {
    let lines: usize = picks.diff.hunks.iter().map(|hunk| hunk.lines.len()).sum();
    if picks.diff.binary {
        "This file has no lines to show"
    } else if picks.diff.hunks.is_empty() {
        "Only its name or its permissions changed"
    } else if picks.ticked.is_none() {
        "The selected version differs from what is shown"
    } else if lines > MOST_LINES {
        "Only the first 20,000 lines of the comparison are shown."
    } else {
        ""
    }
}
