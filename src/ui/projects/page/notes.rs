// SPDX-License-Identifier: MIT

//! Notes that save themselves, the checklist and the copyable snippets.

use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    time::Duration,
};

use gtk::{glib, prelude::*};

use super::{Page, hint, on_click, remove_button, row, stats};
use crate::{
    i18n::tr,
    services::projects::{Project, Snippet, Task},
    ui::{
        accessibility,
        controls::{copyable_text, form_check_button, form_entry},
        page_parts::{label, link},
        paged::PagedList,
        projects::{
            dialogs::{add_snippet, buffer_text, text_area},
            panel::Panel,
        },
        settings::WrapRow,
    },
};

/// Notes are saved once typing pauses this long.
const SAVE_DELAY: Duration = Duration::from_millis(800);
/// How many the cards of the Home tab show at a time.
const TASKS_SHOWN: usize = 5;
const SNIPPETS_SHOWN: usize = 5;

pub(super) struct Notes {
    text: gtk::TextView,
    /// Typed text that is not saved yet; it wins over what another window saved.
    dirty: Cell<bool>,
    loading: Cell<bool>,
    pending: RefCell<Option<glib::SourceId>>,
}

impl Notes {
    fn new(content: &gtk::Box, page: &Weak<Page>) -> Self {
        let (scroll, text) = text_area(110);
        accessibility::set_label(&text, &tr("Notes"));
        content.append(&scroll);
        let page = page.clone();
        text.buffer().connect_changed(move |_| {
            if let Some(page) = page.upgrade() {
                page.notes.typed(&page);
            }
        });
        Self {
            text,
            dirty: Cell::new(false),
            loading: Cell::new(false),
            pending: RefCell::new(None),
        }
    }

    pub(super) fn show(&self, notes: &str) {
        let buffer = self.text.buffer();
        if self.dirty.get() || self.text.has_focus() || buffer_text(&buffer) == notes {
            return;
        }
        self.loading.set(true);
        buffer.set_text(notes);
        self.loading.set(false);
    }

    fn typed(&self, page: &Rc<Page>) {
        if self.loading.get() {
            return;
        }
        self.dirty.set(true);
        let weak = Rc::downgrade(page);
        let source = glib::timeout_add_local_once(SAVE_DELAY, move || {
            if let Some(page) = weak.upgrade() {
                page.notes.pending.take();
                page.notes.save(&page);
            }
        });
        if let Some(earlier) = self.pending.replace(Some(source)) {
            earlier.remove();
        }
    }

    pub(super) fn save(&self, page: &Page) {
        if let Some(source) = self.pending.take() {
            source.remove();
        }
        if !self.dirty.replace(false) {
            return;
        }
        let notes = buffer_text(&self.text.buffer());
        page.edit_in_place(move |project| project.notes.clone_from(&notes));
    }
}

pub(super) struct Tasks {
    list: Rc<PagedList>,
    done: gtk::Label,
    /// The next list to show ends with a task added here.
    added: Cell<bool>,
}

pub(super) fn append_tasks(row: &WrapRow, page: &Weak<Page>) -> Tasks {
    let panel = Panel::new("Checklist");
    let done = label("", "overview-note");
    panel.head.append(&done);
    row.append(&panel.frame);
    let entry = form_entry();
    entry.set_placeholder_text(Some(&tr("Add a task…")));
    entry.set_margin_bottom(4);
    accessibility::set_label(&entry, &tr("Add a task…"));
    let page = page.clone();
    entry.connect_activate(move |entry| {
        let text = entry.text().trim().to_owned();
        if let Some(page) = page.upgrade().filter(|_| !text.is_empty()) {
            page.tasks.added.set(true);
            page.edit(move |project| project.tasks.push(Task { text, done: false }));
            entry.set_text("");
        }
    });
    panel.body.append(&entry);
    let list = PagedList::with_room(TASKS_SHOWN, 4, blank_task);
    list.append_to(&panel.body);
    Tasks {
        list,
        done,
        added: Cell::default(),
    }
}

pub(super) fn show_tasks(page: &Rc<Page>, project: &Project) {
    let Tasks { list, added, .. } = &page.tasks;
    let tasks = project.tasks.iter().enumerate();
    let rows: Vec<gtk::Widget> = tasks
        .map(|(index, task)| task_row(page, index, task).upcast())
        .collect();
    if rows.is_empty() {
        list.say(&tr("No tasks yet"));
    } else {
        list.show(&rows);
    }
    if added.replace(false) {
        list.go_to(rows.len().saturating_sub(1));
    }
    show_progress(page, project);
}

fn show_progress(page: &Page, project: &Project) {
    let done = &page.tasks.done;
    done.set_visible(!project.tasks.is_empty());
    done.set_text(&stats::tasks_done(project));
    page.left_off.show_plan(project);
    stats::show(page);
}

/// Takes the room of a task that is not there.
fn blank_task() -> gtk::Widget {
    let row = row();
    row.append(&task_check(" "));
    row.append(&remove_button("Remove task"));
    row.upcast()
}

fn task_check(text: &str) -> gtk::CheckButton {
    let check = form_check_button("");
    let words = label(text, "project-task");
    words.set_ellipsize(gtk::pango::EllipsizeMode::None);
    words.set_wrap(true);
    words.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    check.set_child(Some(&words));
    check.set_hexpand(true);
    accessibility::set_label(&check, text);
    check
}

fn task_row(page: &Rc<Page>, index: usize, task: &Task) -> gtk::Box {
    let row = row();
    let check = task_check(&task.text);
    check.set_active(task.done);
    let (weak, text) = (Rc::downgrade(page), task.text.clone());
    check.connect_toggled(move |check| {
        let Some(page) = weak.upgrade() else {
            return;
        };
        let (done, text) = (check.is_active(), text.clone());
        page.edit_in_place(move |project| {
            if let Some(task) = same_task(project, index, &text) {
                task.done = done;
            }
        });
        if let Some(project) = page.project() {
            show_progress(&page, &project);
        }
    });
    let remove = remove_button("Remove task");
    let text = task.text.clone();
    on_click(&remove, &Rc::downgrade(page), move |page, _| {
        let text = text.clone();
        page.edit(move |project| {
            if same_task(project, index, &text).is_some() {
                project.tasks.remove(index);
            }
        });
    });
    row.append(&check);
    row.append(&remove);
    row
}

/// The task at `index`, unless another window changed the list meanwhile.
fn same_task<'a>(project: &'a mut Project, index: usize, text: &str) -> Option<&'a mut Task> {
    project
        .tasks
        .get_mut(index)
        .filter(|task| task.text == text)
}

/// Gives back the notes and the list of snippets under them.
pub(super) fn append_notes(row: &WrapRow, page: &Weak<Page>) -> (Notes, Rc<PagedList>) {
    let panel = Panel::new("Notes");
    let notes = Notes::new(&panel.body, page);
    let heading = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    heading.set_margin_top(12);
    let title = label(&tr("Snippets"), "overview-title");
    title.set_hexpand(true);
    let add = link("Add snippet…");
    on_click(&add, page, |page, button| add_snippet(button, &page.id));
    heading.append(&title);
    heading.append(&add);
    panel.body.append(&heading);
    let snippets = PagedList::new(SNIPPETS_SHOWN, 8);
    snippets.append_to(&panel.body);
    row.append(&panel.frame);
    (notes, snippets)
}

pub(super) fn show_snippets(page: &Rc<Page>, project: &Project) {
    let snippets = project.snippets.iter();
    let rows: Vec<gtk::Widget> = snippets
        .map(|snippet| snippet_row(page, snippet).upcast())
        .collect();
    page.snippets.show(&rows);
}

fn snippet_row(page: &Rc<Page>, snippet: &Snippet) -> gtk::Box {
    let row = row();
    let title = hint(&snippet.title);
    title.set_width_chars(14);
    title.set_max_width_chars(14);
    row.append(&title);
    row.append(&copyable_text(&snippet.text, "Copy", "Copied"));
    let remove = remove_button("Remove snippet");
    let gone = snippet.clone();
    on_click(&remove, &Rc::downgrade(page), move |page, _| {
        let gone = gone.clone();
        page.edit(move |project| project.snippets.retain(|snippet| *snippet != gone));
    });
    row.append(&remove);
    row
}
