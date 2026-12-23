// SPDX-License-Identifier: MIT

//! The shelf: items gathered from any folder, tab or window, to copy or move
//! together. It lasts until SFE closes and never touches the files itself.

use std::{cell::RefCell, collections::HashSet, rc::Rc};

use gtk::{gdk, glib, prelude::*};

use super::browser::{BrowserView, compact_display_path, file_drag_content, is_trash_location};
use crate::{
    assets::{self, icons},
    i18n::{count, tr},
    model::{FileEntry, Location},
    services::{ListenerGuard, Listeners},
    ui::accessibility,
};

type Changed = Rc<dyn Fn()>;

#[derive(Default)]
struct Shelf {
    items: RefCell<Vec<FileEntry>>,
    listeners: Rc<Listeners<Changed>>,
}

thread_local! {
    static SHELF: Shelf = Shelf::default();
}

fn items() -> Vec<FileEntry> {
    SHELF.with(|shelf| shelf.items.borrow().clone())
}

/// Changes the items and tells every window when that made a difference.
fn change(edit: impl FnOnce(&mut Vec<FileEntry>)) {
    let listeners = SHELF.with(|shelf| {
        let before = shelf.items.borrow().len();
        edit(&mut shelf.items.borrow_mut());
        (shelf.items.borrow().len() != before).then(|| shelf.listeners.clone())
    });
    if let Some(listeners) = listeners {
        listeners.notify(|listener| listener());
    }
}

/// Whether `entry` can wait on the shelf; an item in Trash is restored instead.
pub(crate) fn takes(entry: &FileEntry) -> bool {
    !is_trash_location(&entry.location) && !entry.location.is_collection()
}

/// Adds the items that are not there yet.
pub(crate) fn add(entries: Vec<FileEntry>) {
    change(|items| {
        for entry in entries.into_iter().filter(takes) {
            if !items.iter().any(|item| item.location == entry.location) {
                items.push(entry);
            }
        }
    });
}

/// Takes items off the shelf once they are no longer where they were.
pub(crate) fn forget(locations: &[Location]) {
    let gone: HashSet<_> = locations.iter().collect();
    change(|items| items.retain(|item| !gone.contains(&item.location)));
}

/// The window's shelf bar, shown while something is on the shelf.
pub(crate) struct Bar {
    pub(crate) widget: gtk::Box,
    label: gtk::Label,
    list: gtk::Box,
    copy: gtk::Button,
    move_here: gtk::Button,
    active: Box<dyn Fn() -> Option<BrowserView>>,
    watch: RefCell<Option<ListenerGuard<Changed>>>,
}

fn text_button(label: &str) -> gtk::Button {
    let button = gtk::Button::with_label(&tr(label));
    button.add_css_class("action-dialog-cancel");
    button.set_valign(gtk::Align::Center);
    button
}

fn icon_button(icon: &str, label: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .child(&assets::primary_icon(icon, 14))
        .has_frame(false)
        .valign(gtk::Align::Center)
        .build();
    button.add_css_class("shelf-remove");
    accessibility::set_tooltip_and_label(&button, &tr(label));
    button
}

impl Bar {
    /// `active` is the view that Copy Here and Move Here act on.
    pub(crate) fn new(active: impl Fn() -> Option<BrowserView> + 'static) -> Rc<Self> {
        let widget = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        widget.add_css_class("shelf-bar");
        let label = gtk::Label::new(None);
        let summary = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        summary.append(&assets::primary_icon(icons::BOX, 16));
        summary.append(&label);
        let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
        list.add_css_class("shelf-list");
        let scroll = gtk::ScrolledWindow::builder()
            .child(&list)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .max_content_height(320)
            .width_request(360)
            .build();
        let popover = gtk::Popover::builder()
            .child(&scroll)
            .has_arrow(false)
            .build();
        popover.add_css_class("shelf-popover");
        let show = gtk::MenuButton::builder()
            .child(&summary)
            .popover(&popover)
            .direction(gtk::ArrowType::Up)
            .has_frame(false)
            .build();
        show.add_css_class("shelf-summary");
        let space = gtk::Box::builder().hexpand(true).build();
        let copy = text_button("Copy Here");
        let move_here = text_button("Move Here");
        let clear = icon_button(icons::X, "Clear the shelf");
        clear.connect_clicked(|_| change(Vec::clear));
        for child in [
            show.upcast_ref::<gtk::Widget>(),
            space.upcast_ref(),
            copy.upcast_ref(),
            move_here.upcast_ref(),
            clear.upcast_ref(),
        ] {
            widget.append(child);
        }
        drag_all_from(&show);
        accept_drops(&widget);
        let bar = Rc::new(Self {
            widget,
            label,
            list,
            copy,
            move_here,
            active: Box::new(active),
            watch: RefCell::default(),
        });
        bar.connect();
        bar.refresh();
        bar
    }

    fn connect(self: &Rc<Self>) {
        for (button, moving) in [(&self.copy, false), (&self.move_here, true)] {
            let weak = Rc::downgrade(self);
            button.connect_clicked(move |_| {
                if let Some(bar) = weak.upgrade() {
                    bar.bring_here(moving);
                }
            });
        }
        let weak = Rc::downgrade(self);
        let changed: Changed = Rc::new(move || {
            if let Some(bar) = weak.upgrade() {
                bar.refresh();
            }
        });
        let guard = SHELF.with(|shelf| shelf.listeners.add(changed));
        self.watch.replace(Some(guard));
    }

    fn refresh(&self) {
        let items = items();
        self.widget.set_visible(!items.is_empty());
        self.label.set_text(&count("on_the_shelf", items.len()));
        while let Some(row) = self.list.first_child() {
            self.list.remove(&row);
        }
        for item in items {
            self.list.append(&item_row(item));
        }
    }

    /// A moved item leaves the shelf when its move is done; a copied one stays.
    fn bring_here(&self, moving: bool) {
        let Some(view) = (self.active)() else {
            return;
        };
        let destination = view
            .browser()
            .active_location()
            .filter(|location| !location.is_collection() && !is_trash_location(location));
        let result = match destination {
            Some(destination) => view.transfer_to_location(items(), destination, moving),
            None => Err("Open the folder the items should go to"),
        };
        if let Err(reason) = result {
            super::notice::show_status(&view.overlay(), &tr(reason), super::projects::NOTICE_TIME);
        }
    }
}

fn item_row(item: FileEntry) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let text = gtk::Box::new(gtk::Orientation::Vertical, 0);
    text.set_hexpand(true);
    let folder = item
        .location
        .parent()
        .as_ref()
        .map_or_else(String::new, compact_display_path);
    for (shown, class) in [
        (item.display_name.as_str(), "shelf-item-name"),
        (folder.as_str(), "shelf-item-folder"),
    ] {
        let label = gtk::Label::new(Some(shown));
        label.add_css_class(class);
        label.set_xalign(0.0);
        label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        text.append(&label);
    }
    let remove = icon_button(icons::X, "Take off the shelf");
    let location = item.location.clone();
    // The click still runs on this row, so it goes only afterwards.
    remove.connect_clicked(move |_| {
        let location = location.clone();
        glib::idle_add_local_once(move || forget(&[location]));
    });
    row.append(&text);
    row.append(&remove);
    row
}

fn drag_all_from(widget: &impl IsA<gtk::Widget>) {
    let drag = gtk::DragSource::new();
    drag.set_actions(gdk::DragAction::COPY | gdk::DragAction::MOVE);
    drag.connect_prepare(|source, _, _| file_drag_content(source, &items()));
    widget.add_controller(drag);
}

fn accept_drops(widget: &gtk::Box) {
    let drop = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
    drop.connect_drop(|_, value, _, _| {
        let Some(locations) = super::browser::locations_from_file_list_value(value) else {
            return false;
        };
        glib::spawn_future_local(async move {
            let mut entries = Vec::new();
            for location in locations {
                if let Ok(entry) = crate::adapters::query_file_entry(location).await {
                    entries.push(entry);
                }
            }
            add(entries);
        });
        true
    });
    widget.add_controller(drop);
}

#[cfg(test)]
mod tests;
