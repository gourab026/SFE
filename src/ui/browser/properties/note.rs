// SPDX-License-Identifier: MIT

//! The Note section of a file's properties. It saves when the field is left.

use std::{cell::RefCell, path::PathBuf, rc::Rc};

use gtk::{gio, glib, prelude::*};

use crate::{
    i18n::tr,
    services::file_tags::{TagError, note},
    ui::{
        accessibility,
        projects::dialogs::{buffer_text, text_area},
    },
};

const HEIGHT: i32 = 56;

struct NoteSection {
    path: PathBuf,
    /// What the file holds. `None` until it was read, and when it can't be changed here.
    saved: RefCell<Option<String>>,
    text: gtk::TextView,
    message: gtk::Label,
}

pub(super) fn section(path: PathBuf) -> gtk::Box {
    let widget = gtk::Box::new(gtk::Orientation::Vertical, 8);
    widget.add_css_class("properties-tags");
    let title = gtk::Label::new(Some(&tr("NOTE")));
    title.add_css_class("properties-section-title");
    title.set_xalign(0.0);
    let (scroll, text) = text_area(HEIGHT);
    text.set_sensitive(false);
    accessibility::set_label(&text, &tr("Note"));
    let message = gtk::Label::builder()
        .xalign(0.0)
        .wrap(true)
        .visible(false)
        .build();
    message.add_css_class("properties-tags-message");
    widget.append(&title);
    widget.append(&scroll);
    widget.append(&message);

    let section = Rc::new(NoteSection {
        path,
        saved: RefCell::default(),
        text,
        message,
    });
    section.connect_leaving();
    section.load();
    // Closing the dialog keeps what was typed, and owns the section until then.
    widget.connect_unmap(move |_| section.save());
    widget
}

impl NoteSection {
    fn connect_leaving(self: &Rc<Self>) {
        let focus = gtk::EventControllerFocus::new();
        let weak = Rc::downgrade(self);
        focus.connect_leave(move |_| {
            if let Some(section) = weak.upgrade() {
                section.save();
            }
        });
        self.text.add_controller(focus);
        let weak = Rc::downgrade(self);
        self.text.buffer().connect_changed(move |buffer| {
            if let Some(section) = weak.upgrade() {
                let too_long = buffer.char_count() > note::MAX_NOTE_CHARS as i32;
                section.say(too_long.then(|| error_text(&TagError::TooMany)));
            }
        });
    }

    fn load(self: &Rc<Self>) {
        let path = self.path.clone();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let read = gio::spawn_blocking(move || note::read(&path)).await;
            let Some(section) = weak.upgrade() else {
                return;
            };
            match read.unwrap_or_else(|_| Err(stopped())) {
                Ok(text) => {
                    section.text.buffer().set_text(&text);
                    section.text.set_sensitive(true);
                    section.saved.replace(Some(text));
                }
                Err(error) => section.say(Some(error_text(&error))),
            }
        });
    }

    fn save(self: &Rc<Self>) {
        let text = buffer_text(&self.text.buffer());
        let changed = self
            .saved
            .borrow()
            .as_ref()
            .is_some_and(|saved| *saved != text);
        if !changed || text.chars().count() > note::MAX_NOTE_CHARS {
            return;
        }
        let before = self.saved.replace(Some(text.clone()));
        let path = self.path.clone();
        let section = self.clone();
        glib::spawn_future_local(async move {
            let written = gio::spawn_blocking(move || note::write(&path, &text)).await;
            if let Err(error) = written.unwrap_or_else(|_| Err(stopped())) {
                section.saved.replace(before);
                section.say(Some(error_text(&error)));
            }
        });
    }

    fn say(&self, text: Option<String>) {
        self.message.set_visible(text.is_some());
        self.message.set_text(&text.unwrap_or_default());
    }
}

fn stopped() -> TagError {
    TagError::Io(std::io::Error::other("stopped"))
}

fn error_text(error: &TagError) -> String {
    match error {
        TagError::Unsupported => tr("This drive can't store notes."),
        TagError::Denied => tr("You can't change this item's note."),
        TagError::NotAFileOrFolder => tr("Only files and folders can have notes."),
        TagError::TooMany => tr("This note is too long to save. 2,000 characters fit at most."),
        TagError::Io(error) => rust_i18n::t!(
            "Could not read or save the note: %{error}",
            error = error.to_string()
        )
        .into_owned(),
    }
}

#[cfg(test)]
mod tests;
