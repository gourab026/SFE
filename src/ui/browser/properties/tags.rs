// SPDX-License-Identifier: MIT

//! The Tags section of a file's properties: chips for its tags and a field to add one.

use std::{cell::RefCell, path::PathBuf, rc::Rc};

use gtk::{gio, glib, prelude::*};

use crate::{
    assets::{self, icons},
    services::file_tags::{self, TagError, TagInput},
    ui::accessibility,
};

struct TagsSection {
    path: PathBuf,
    tags: RefCell<Vec<String>>,
    chips: gtk::FlowBox,
    entry: gtk::Entry,
    message: gtk::Label,
}

/// Builds the section and starts reading the item's tags off the interface thread.
pub(super) fn section(path: PathBuf) -> gtk::Box {
    let widget = gtk::Box::new(gtk::Orientation::Vertical, 8);
    widget.add_css_class("properties-tags");
    let title = gtk::Label::new(Some(&crate::i18n::tr("TAGS")));
    title.add_css_class("properties-section-title");
    title.set_xalign(0.0);
    widget.append(&title);

    let chips = gtk::FlowBox::new();
    chips.add_css_class("properties-tag-list");
    chips.set_selection_mode(gtk::SelectionMode::None);
    chips.set_column_spacing(6);
    chips.set_row_spacing(6);
    chips.set_max_children_per_line(12);
    chips.set_visible(false);
    widget.append(&chips);

    let entry = crate::ui::controls::form_entry();
    entry.set_placeholder_text(Some(&crate::i18n::tr("Add a tag and press Enter")));
    accessibility::set_label(&entry, &crate::i18n::tr("Add a tag"));
    entry.set_max_length(file_tags::MAX_TAG_CHARS as i32);
    entry.set_sensitive(false);
    widget.append(&entry);

    let message = gtk::Label::new(None);
    message.add_css_class("properties-tags-message");
    message.set_xalign(0.0);
    message.set_wrap(true);
    message.set_visible(false);
    widget.append(&message);

    let section = Rc::new(TagsSection {
        path,
        tags: RefCell::default(),
        chips,
        entry,
        message,
    });
    let weak = Rc::downgrade(&section);
    section.entry.connect_activate(move |entry| {
        if let Some(section) = weak.upgrade() {
            section.add(&entry.text());
        }
    });
    section.load();
    // Owns the section until the widget goes; the section holds only its children.
    widget.connect_destroy(move |_| {
        section.tags.take();
    });
    widget
}

impl TagsSection {
    fn load(self: &Rc<Self>) {
        let path = self.path.clone();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let read = gio::spawn_blocking(move || file_tags::read(&path)).await;
            let Some(section) = weak.upgrade() else {
                return;
            };
            match read.unwrap_or_else(|_| Err(TagError::Io(std::io::Error::other("stopped")))) {
                Ok(tags) => {
                    section.entry.set_sensitive(true);
                    section.show(tags);
                }
                Err(error) => section.fail(&error),
            }
        });
    }

    fn add(self: &Rc<Self>, text: &str) {
        let tag = match file_tags::clean(text) {
            Ok(tag) => tag,
            Err(TagInput::Empty) => return,
            Err(input) => return self.say(&input_text(input)),
        };
        let mut tags = self.tags.borrow().clone();
        if tags.contains(&tag) {
            self.entry.set_text("");
            return;
        }
        tags.push(tag);
        self.save(tags);
    }

    fn remove(self: &Rc<Self>, tag: &str) {
        let tags = self
            .tags
            .borrow()
            .iter()
            .filter(|known| *known != tag)
            .cloned()
            .collect();
        self.save(tags);
    }

    fn save(self: &Rc<Self>, tags: Vec<String>) {
        self.entry.set_sensitive(false);
        let path = self.path.clone();
        let stored = tags.clone();
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let written = gio::spawn_blocking(move || file_tags::write(&path, &stored)).await;
            let Some(section) = weak.upgrade() else {
                return;
            };
            section.entry.set_sensitive(true);
            match written.unwrap_or_else(|_| Err(TagError::Io(std::io::Error::other("stopped")))) {
                Ok(()) => {
                    section.entry.set_text("");
                    section.show(tags);
                }
                Err(error) => section.fail(&error),
            }
            section.entry.grab_focus();
        });
    }

    fn show(self: &Rc<Self>, tags: Vec<String>) {
        self.message.set_visible(false);
        while let Some(child) = self.chips.first_child() {
            self.chips.remove(&child);
        }
        for tag in &tags {
            self.chips.append(&self.chip(tag));
        }
        self.chips.set_visible(!tags.is_empty());
        self.tags.replace(tags);
    }

    fn chip(self: &Rc<Self>, tag: &str) -> gtk::Box {
        let chip = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        chip.add_css_class("keymap-chip");
        chip.add_css_class("properties-tag");
        let label = gtk::Label::new(Some(tag));
        label.add_css_class("keymap-chip-key");
        label.set_valign(gtk::Align::Center);
        chip.append(&label);
        let remove = gtk::Button::builder()
            .child(&assets::primary_icon(icons::X, 12))
            .tooltip_text(crate::i18n::tr("Remove"))
            .valign(gtk::Align::Center)
            .build();
        remove.add_css_class("keymap-chip-remove");
        remove.set_has_frame(false);
        accessibility::set_label(&remove, &rust_i18n::t!("Remove the tag %{tag}", tag = tag));
        let weak = Rc::downgrade(self);
        let tag = tag.to_owned();
        remove.connect_clicked(move |_| {
            if let Some(section) = weak.upgrade() {
                section.remove(&tag);
            }
        });
        chip.append(&remove);
        chip
    }

    fn fail(&self, error: &TagError) {
        if matches!(error, TagError::Unsupported | TagError::NotAFileOrFolder) {
            self.entry.set_sensitive(false);
        }
        self.say(&error_text(error));
    }

    fn say(&self, text: &str) {
        self.message.set_text(text);
        self.message.set_visible(true);
    }
}

fn input_text(input: TagInput) -> String {
    match input {
        TagInput::Empty => String::new(),
        TagInput::HasSeparator => crate::i18n::tr("A tag can't contain a comma or a line break."),
        TagInput::TooLong => crate::i18n::tr("A tag can have at most 64 characters."),
    }
}

fn error_text(error: &TagError) -> String {
    match error {
        TagError::Unsupported => crate::i18n::tr("This drive can't store tags."),
        TagError::Denied => crate::i18n::tr("You can't change this item's tags."),
        TagError::NotAFileOrFolder => crate::i18n::tr("Only files and folders can have tags."),
        TagError::TooMany => crate::i18n::tr("An item can have at most 32 tags."),
        TagError::Io(error) => rust_i18n::t!(
            "Could not read or save the tags: %{error}",
            error = error.to_string()
        )
        .into_owned(),
    }
}

#[cfg(test)]
mod tests;
