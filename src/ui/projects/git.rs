// SPDX-License-Identifier: MIT

//! A project's Git page. It shows what is in the repository right now, and does
//! nothing to it that was not clicked.

use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    path::{Path, PathBuf},
    rc::{Rc, Weak},
    sync::atomic::Ordering,
};

use gtk::{gio, glib, prelude::*};

use self::{
    bar::Bar,
    commit::CommitBox,
    conflicts::Conflicts,
    diff::DiffView,
    files::Files,
    history::History,
    last::CommitView,
    messages::{Message, Remedy, Tone, explain, started_elsewhere},
    notice::{Notice, Run},
    online::Request,
};
use super::panel::column;
use crate::{
    model::Location,
    services::{
        git::{self, Approvals, Changer, Denied, Look, Unfinished},
        projects::GitAutomations,
    },
    ui::{
        browser::{WeakBrowserView, launch_terminal},
        latest::Latest,
        settings::WrapRow,
    },
};

mod bar;
mod branches;
mod commands;
mod commit;
mod conflicts;
mod details;
mod diff;
mod discard;
mod files;
mod graph;
mod habits;
mod history;
mod last;
mod messages;
mod notice;
mod online;
mod parts;
mod remotes;
mod risks;
mod watch;
mod work;

/// Width of the file list; the diff takes the rest.
const LIST_WIDTH: i32 = 392;

pub(super) struct Git {
    weak: Weak<Self>,
    view: WeakBrowserView,
    pub(super) widget: gtk::Box,
    tops: RefCell<Vec<PathBuf>>,
    top: RefCell<Option<PathBuf>>,
    look: RefCell<Option<Rc<Look>>>,
    reading: Latest,
    /// A read waits for the running work to end.
    waits: Cell<bool>,
    /// Something was done, so the widgets may show what was asked rather than what is.
    acted: Cell<bool>,
    /// The message is about not seeing the repository, and goes once it is seen.
    passing: Cell<bool>,
    /// What to ask the server again after it could not be reached.
    again: RefCell<Option<Request>>,
    bar: Bar,
    notice: Notice,
    surface: WrapRow,
    files: Files,
    commit: CommitBox,
    diff: DiffView,
    /// The last commit, while there is nothing else to show.
    last: Rc<CommitView>,
    /// Takes the place of the changes during a merge.
    conflicts: Rc<Conflicts>,
    history: History,
    shows_history: Cell<bool>,
    watch: watch::Watch,
    habits: RefCell<GitAutomations>,
    was_opened: Cell<bool>,
    suggesting: Latest,
    /// Repositories with what was already suggested for them.
    suggested: RefCell<BTreeSet<(PathBuf, String)>>,
}

impl Git {
    pub(super) fn new(view: &WeakBrowserView) -> Rc<Self> {
        let git = Rc::new_cyclic(|weak: &Weak<Self>| {
            let widget = column();
            widget.set_spacing(12);
            let surface = WrapRow::new(0).with_equal_heights().filling_lines();
            surface.add_css_class("git-surface");
            surface.set_overflow(gtk::Overflow::Hidden);
            let left = gtk::Box::new(gtk::Orientation::Vertical, 0);
            left.add_css_class("git-left");
            left.set_width_request(LIST_WIDTH);
            let git = Self {
                weak: weak.clone(),
                view: view.clone(),
                widget,
                tops: RefCell::default(),
                top: RefCell::default(),
                look: RefCell::default(),
                reading: Latest::default(),
                waits: Cell::default(),
                acted: Cell::default(),
                passing: Cell::default(),
                again: RefCell::default(),
                bar: Bar::new(weak),
                notice: Notice::new(),
                surface,
                files: Files::new(weak),
                commit: CommitBox::new(weak),
                diff: DiffView::new(weak),
                last: CommitView::new(weak, true),
                conflicts: Conflicts::new(weak),
                history: History::new(weak),
                shows_history: Cell::default(),
                watch: watch::Watch::default(),
                habits: RefCell::default(),
                was_opened: Cell::default(),
                suggesting: Latest::default(),
                suggested: RefCell::default(),
            };
            left.append(&git.files.widget);
            let room = gtk::Box::new(gtk::Orientation::Vertical, 0);
            room.set_vexpand(true);
            left.append(&room);
            left.append(&git.commit.widget);
            git.surface.append(&left);
            git.surface.append(&git.diff.widget);
            git.hide_parts();
            git.widget.append(&git.bar.widget);
            git.widget.append(&git.notice.widget);
            git.widget.append(&git.surface);
            git.widget.append(&git.last.widget);
            git.widget.append(&git.conflicts.widget);
            git.widget.append(&git.history.widget);
            git
        });
        let weak = git.weak.clone();
        git.widget.connect_map(move |_| {
            if let Some(git) = weak.upgrade() {
                git.watch_repository();
                git.read();
            }
        });
        let weak = git.weak.clone();
        git.widget.connect_unmap(move |_| {
            if let Some(git) = weak.upgrade() {
                git.watch.stop();
            }
        });
        watch::read_on_enter(&git.weak, &git.widget);
        git
    }

    /// Shows one of these repositories, the same as before while it is among them.
    pub(super) fn set_repositories(&self, tops: Vec<PathBuf>) {
        let stays = self
            .top
            .borrow()
            .as_ref()
            .is_some_and(|top| tops.contains(top));
        let first = tops.first().cloned();
        self.tops.replace(tops);
        if stays {
            self.read();
        } else {
            self.show_repository(first);
        }
    }

    fn show_repository(&self, top: Option<PathBuf>) {
        self.reading.cancel();
        self.suggesting.cancel();
        self.top.replace(top);
        self.look.take();
        self.notice.hide();
        self.hide_parts();
        self.commit.clear();
        self.diff.show(None, None);
        self.last.show(self, None);
        self.conflicts.forget();
        self.history.forget();
        self.bar
            .show_place(self.top.borrow().as_deref(), &self.tops.borrow());
        self.watch_repository();
        self.read();
    }

    fn watch_repository(&self) {
        self.watch.stop();
        if let Some(top) = self.top().filter(|_| self.widget.is_mapped()) {
            self.watch.start(&self.weak, &top);
        }
    }

    fn top(&self) -> Option<PathBuf> {
        self.top.borrow().clone()
    }

    fn seen(&self) -> Option<Rc<Look>> {
        self.look.borrow().clone()
    }

    /// Looks at the repository again, once nothing is running in it.
    pub(super) fn read(&self) {
        let Some(top) = self.top().filter(|_| self.widget.is_mapped()) else {
            return;
        };
        if work::is_busy(&top) {
            if self.look.borrow().is_none() {
                let text = "It goes on when you leave this page.";
                self.tell(
                    &Message::new(Tone::Working, "Git is still working here", text),
                    None,
                );
                self.passing.set(true);
            }
            self.read_when_idle(&top);
            return;
        }
        let cancel = self.reading.start();
        let weak = self.weak.clone();
        glib::spawn_future_local(async move {
            let place = top.clone();
            let look = gio::spawn_blocking(move || Approvals::default().open(&place)?.look()).await;
            let Some(git) = weak.upgrade() else {
                return;
            };
            // Work that began meanwhile reads again at its end.
            if cancel.load(Ordering::Relaxed) || work::is_busy(&top) {
                return;
            }
            match look.unwrap_or(Err(Denied::Unreadable)) {
                Ok(look) => git.show(look),
                Err(denied) => git.show_closed(&denied),
            }
        });
    }

    fn read_when_idle(&self, top: &Path) {
        if self.waits.replace(true) {
            return;
        }
        let weak = self.weak.clone();
        work::when_idle(top, move || {
            if let Some(git) = weak.upgrade() {
                git.waits.set(false);
                git.read();
            }
        });
    }

    fn show(&self, look: Look) {
        self.bar.show_age(look.fetched);
        if self.passing.take() {
            self.notice.hide();
        }
        let is_new = self.look.borrow().as_deref() != Some(&look);
        if self.acted.take() || is_new {
            let look = Rc::new(look);
            let before = self.look.replace(Some(look.clone()));
            self.bar.show(&look);
            self.files.show(&look);
            self.commit.show(&look);
            self.show_part();
            self.show_unfinished(before.as_deref(), &look);
            self.look_for_suggestions(&look);
        }
        // The content of a file can change while its place in the list does not.
        if self.is_merging() {
            self.conflicts.read(self);
        } else {
            self.show_file();
        }
    }

    fn show_unfinished(&self, before: Option<&Look>, look: &Look) {
        let was = before.and_then(|before| before.unfinished);
        match look.unfinished {
            // The page itself shows what is left to do.
            Some(Unfinished::Merge) => {}
            Some(unfinished) => {
                let (message, remedy) = started_elsewhere(unfinished);
                self.tell(&message, remedy);
            }
            None if was.is_some_and(|was| was != Unfinished::Merge) => self.notice.hide(),
            None => {}
        }
    }

    /// The repository could not be looked at, so nothing of it may be changed here.
    fn show_closed(&self, denied: &Denied) {
        self.look.take();
        self.hide_parts();
        self.bar.show_closed();
        self.show_denied(denied);
        self.passing.set(true);
    }

    fn show_file(&self) {
        let file = self.files.selected();
        let count = self.seen().zip(file.as_ref()).and_then(|(look, file)| {
            let count = look.counts.get(&file.path);
            count.copied()
        });
        self.diff.show(file.as_ref(), count);
    }

    fn hide_parts(&self) {
        self.surface.set_visible(false);
        self.last.widget.set_visible(false);
        self.conflicts.widget.set_visible(false);
        self.history.widget.set_visible(false);
    }

    /// Shows the changes or the history, whichever is chosen in the bar.
    fn show_part(&self) {
        let Some(look) = self.seen() else {
            return;
        };
        let (history, merging) = (self.shows_history.get(), self.is_merging());
        let last = look
            .last
            .as_ref()
            .filter(|_| !history && !merging && look.files.is_empty());
        self.surface
            .set_visible(!history && !merging && last.is_none());
        if merging {
            self.conflicts.widget.set_visible(!history);
        } else {
            self.conflicts.forget();
        }
        self.last.show(self, last);
        self.history.widget.set_visible(history);
        if history {
            self.history.read(self);
        }
    }

    fn is_merging(&self) -> bool {
        let look = self.look.borrow();
        look.as_ref()
            .is_some_and(|look| look.unfinished == Some(Unfinished::Merge))
    }

    /// Goes to the other part when the bar says so.
    fn turn_to(&self, history: bool) {
        if self.shows_history.replace(history) != history {
            self.show_part();
        }
    }

    fn show_changes(&self) {
        self.bar.choose(false);
    }

    fn show_history_of(&self, path: &Path) {
        self.shows_history.set(true);
        self.bar.choose(true);
        self.hide_parts();
        self.history.widget.set_visible(true);
        self.history.show_file(self, Some(path.to_owned()));
    }

    /// Whether `file` is in one of the repositories, so that its history shows now.
    pub(super) fn show_history_from_menu(&self, file: &Path) -> bool {
        let top = git::repository_of(file);
        let Some(top) = top.filter(|top| self.tops.borrow().contains(top)) else {
            return false;
        };
        let Ok(path) = file.strip_prefix(&top).map(Path::to_owned) else {
            return false;
        };
        if self.top().as_ref() != Some(&top) {
            self.show_repository(Some(top));
        }
        self.show_history_of(&path);
        true
    }

    pub(super) fn show_changes_in(&self, top: &Path) -> bool {
        if !self.tops.borrow().iter().any(|known| known == top) {
            return false;
        }
        if self.top().as_deref() != Some(top) {
            self.show_repository(Some(top.to_owned()));
        }
        self.show_changes();
        true
    }

    /// Reads something about the repository beside the running work, for `done`.
    fn look_into<T: Send + 'static>(
        &self,
        latest: &Latest,
        job: impl FnOnce(&Changer) -> Result<T, Denied> + Send + 'static,
        done: impl FnOnce(&Self, T) + 'static,
    ) {
        let Some(top) = self.top() else {
            return;
        };
        let cancel = latest.start();
        let weak = self.weak.clone();
        glib::spawn_future_local(async move {
            let place = top.clone();
            let look = move || job(&Approvals::default().open(&place)?);
            let found = gio::spawn_blocking(look).await;
            let Some(git) = weak.upgrade() else {
                return;
            };
            if cancel.load(Ordering::Relaxed) || git.top().as_ref() != Some(&top) {
                return;
            }
            match found.unwrap_or(Err(Denied::Unreadable)) {
                Ok(found) => done(&git, found),
                Err(denied) => git.show_denied(&denied),
            }
        });
    }

    /// Does `job` in the repository, then `done` with its result, and looks again.
    fn act<T: Send + 'static>(
        &self,
        job: impl FnOnce(&Changer) -> Result<T, Denied> + Send + 'static,
        done: impl FnOnce(&Self, T) + 'static,
    ) {
        self.act_or(job, |git, result| match result {
            Ok(result) => done(git, result),
            Err(denied) => git.show_denied(&denied),
        });
    }

    fn act_or<T: Send + 'static>(
        &self,
        job: impl FnOnce(&Changer) -> Result<T, Denied> + Send + 'static,
        done: impl FnOnce(&Self, Result<T, Denied>) + 'static,
    ) {
        let Some(top) = self.top() else {
            return;
        };
        self.reading.cancel();
        self.acted.set(true);
        // Only asking a server is worth the very same try again.
        self.again.take();
        let (weak, place) = (self.weak.clone(), top.clone());
        work::run(&top, job, move |result| {
            // Another repository may show by now.
            let git = weak.upgrade();
            if let Some(git) = git.filter(|git| git.top().as_ref() == Some(&place)) {
                done(&git, result);
            }
        });
        self.read_when_idle(&top);
    }

    fn show_denied(&self, denied: &Denied) {
        let (message, remedy) = explain(denied);
        self.tell(&message, remedy);
    }

    fn tell(&self, message: &Message, remedy: Option<Remedy>) {
        let offer = remedy.and_then(|remedy| self.offer(remedy));
        self.passing.set(false);
        self.notice.show(message, offer);
    }

    /// The button for what helps, or `None` when nothing here does.
    fn offer(&self, remedy: Remedy) -> Option<(&'static str, Run)> {
        let name = match &remedy {
            Remedy::Retry => {
                self.again.borrow().as_ref()?;
                "Retry"
            }
            Remedy::Terminal => "Open terminal",
            Remedy::Merge => "Pull and merge",
            Remedy::AddRemote => "Add remote…",
            Remedy::ChooseRemote(_) => "Choose…",
            Remedy::Commands(_) => "View commands…",
            Remedy::Details(_) => "Details",
        };
        let weak = self.weak.clone();
        let run = move || {
            if let Some(git) = weak.upgrade() {
                git.carry_out(&remedy);
            }
        };
        Some((name, Box::new(run)))
    }

    fn carry_out(&self, remedy: &Remedy) {
        match remedy {
            Remedy::Retry => {
                let request = self.again.borrow().clone();
                if let Some(request) = request {
                    self.go_online(request);
                }
            }
            Remedy::Terminal => {
                if let Some(top) = self.top() {
                    launch_terminal(&Location::local(&top), &self.widget);
                }
            }
            Remedy::Merge => self.go_online(Request::Merge),
            Remedy::AddRemote => remotes::add(self),
            Remedy::ChooseRemote(names) => remotes::choose(self, names),
            Remedy::Commands(programs) => commands::ask(self, programs),
            Remedy::Details(words) => details::show(&self.widget, words),
        }
    }

    fn open_file(&self, path: &Path) {
        if let (Some(view), Some(top)) = (self.view.upgrade(), self.top()) {
            view.browser()
                .open_location(Location::local(top.join(path)));
        }
    }
}

/// Runs `run` with the page as long as it is there.
fn on_click(button: &gtk::Button, git: &Weak<Git>, run: impl Fn(&Git) + 'static) {
    let git = git.clone();
    button.connect_clicked(move |_| {
        if let Some(git) = git.upgrade() {
            run(&git);
        }
    });
}
