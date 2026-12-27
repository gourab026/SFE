// SPDX-License-Identifier: MIT

//! Long lists cut into pages, and the buttons that turn them.

use std::{
    cell::{Cell, RefCell},
    ops::Range,
    rc::Rc,
};

use gtk::{glib, prelude::*};

use super::{accessibility, controls::pane_header_action, page_parts::label};
use crate::{assets::icons, i18n::tr};

/// The most rows a list about a project shows at a time.
pub(super) const ROWS: usize = 8;

/// Which page of a list shows.
#[derive(Clone, Copy, Debug)]
struct Place {
    size: usize,
    total: usize,
    page: usize,
}

impl Place {
    fn pages(self) -> usize {
        self.total.div_ceil(self.size).max(1)
    }

    fn at(self, page: usize) -> Self {
        Self {
            page: page.min(self.pages() - 1),
            ..self
        }
    }

    fn range(self) -> Range<usize> {
        let first = self.page * self.size;
        first..(first + self.size).min(self.total)
    }
}

pub(super) struct Pager {
    pub(super) widget: gtk::Box,
    shown: gtk::Label,
    page: gtk::Label,
    previous: gtk::Button,
    next: gtk::Button,
    place: Cell<Place>,
    /// Leaves the buttons their room while there is only one page.
    keeps_room: bool,
    turned: RefCell<Option<Rc<dyn Fn()>>>,
}

impl Pager {
    pub(super) fn new(size: usize, keeps_room: bool) -> Rc<Self> {
        let widget = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let shown = label("", "overview-note");
        shown.set_hexpand(true);
        let pager = Rc::new(Self {
            shown,
            page: label("", "overview-note"),
            previous: turn_button(icons::ARROW_LEFT, "Previous page"),
            next: turn_button(icons::ARROW_RIGHT, "Next page"),
            place: Cell::new(Place {
                size,
                total: 0,
                page: 0,
            }),
            keeps_room,
            turned: RefCell::default(),
            widget,
        });
        pager.widget.append(&pager.shown);
        pager.widget.append(&pager.previous);
        pager.widget.append(&pager.page);
        pager.widget.append(&pager.next);
        for (button, forward) in [(&pager.previous, false), (&pager.next, true)] {
            let weak = Rc::downgrade(&pager);
            button.connect_clicked(move |_| {
                if let Some(pager) = weak.upgrade() {
                    pager.turn(forward);
                }
            });
        }
        pager.show();
        pager
    }

    /// Calls `run` after the user turned to another page.
    pub(super) fn connect_turned(&self, run: impl Fn() + 'static) {
        self.turned.replace(Some(Rc::new(run)));
    }

    /// The rows on the page that shows, out of all of them.
    pub(super) fn range(&self) -> Range<usize> {
        self.place.get().range()
    }

    /// Stays on the page, or goes to the last one when there are fewer now.
    pub(super) fn set_total(&self, total: usize) {
        let place = Place {
            total,
            ..self.place.get()
        };
        self.go(place.at(place.page));
    }

    /// Goes to the page with the row `index`.
    pub(super) fn go_to(&self, index: usize) {
        let place = self.place.get();
        self.go(place.at(index / place.size));
    }

    fn turn(&self, forward: bool) {
        let place = self.place.get();
        self.go(place.at(if forward {
            place.page + 1
        } else {
            place.page.saturating_sub(1)
        }));
        let turned = self.turned.borrow().clone();
        if let Some(turned) = turned {
            turned();
        }
    }

    fn go(&self, place: Place) {
        self.place.set(place);
        self.show();
    }

    fn show(&self) {
        let place = self.place.get();
        let (range, pages) = (place.range(), place.pages());
        self.shown.set_text(&rust_i18n::t!(
            "%{first}–%{last} of %{total}",
            first = (range.start + 1).min(range.end),
            last = range.end,
            total = place.total
        ));
        self.page.set_text(&format!("{} / {pages}", place.page + 1));
        let (back, onward) = (place.page > 0, place.page + 1 < pages);
        let focused = self.previous.has_focus() || self.next.has_focus();
        self.previous.set_sensitive(back);
        self.next.set_sensitive(onward);
        // A button that is turned off gives its focus away, which can scroll the page.
        if focused && back != onward {
            let left = if back { &self.previous } else { &self.next };
            left.grab_focus();
        }
        if self.keeps_room {
            self.widget.set_opacity(f64::from(u8::from(pages > 1)));
        } else {
            self.widget.set_visible(pages > 1);
        }
    }
}

fn turn_button(icon: &str, name: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .child(&crate::assets::primary_icon(icon, 14))
        .has_frame(false)
        .build();
    pane_header_action(&button);
    accessibility::set_tooltip_and_label(&button, &tr(name));
    button
}

type Blank = fn() -> gtk::Widget;

/// A list whose pages are all as tall as the tallest, so that turning one moves nothing.
pub(super) struct PagedList {
    pub(super) rows: gtk::Stack,
    pub(super) pager: Rc<Pager>,
    spacing: i32,
    /// Makes a row like the others, to measure the room for a page with.
    blank: Option<Blank>,
}

impl PagedList {
    pub(super) fn new(size: usize, spacing: i32) -> Rc<Self> {
        Self::build(size, spacing, None)
    }

    /// As tall as `size` rows like `blank`, whatever it shows. Taller rows scroll.
    pub(super) fn with_room(size: usize, spacing: i32, blank: Blank) -> Rc<Self> {
        Self::build(size, spacing, Some(blank))
    }

    fn build(size: usize, spacing: i32, blank: Option<Blank>) -> Rc<Self> {
        let list = Rc::new(Self {
            rows: gtk::Stack::builder().vhomogeneous(blank.is_none()).build(),
            pager: Pager::new(size, blank.is_some()),
            spacing,
            blank,
        });
        let weak = Rc::downgrade(&list);
        list.pager.connect_turned(move || {
            if let Some(list) = weak.upgrade() {
                list.show_page();
            }
        });
        list
    }

    pub(super) fn append_to(&self, parent: &gtk::Box) {
        match self.blank {
            Some(blank) => parent.append(&self.in_fixed_room(blank)),
            None => parent.append(&self.rows),
        }
        parent.append(&self.pager.widget);
    }

    fn in_fixed_room(&self, blank: Blank) -> gtk::Overlay {
        let room = gtk::Box::new(gtk::Orientation::Vertical, self.spacing);
        for _ in 0..self.pager.place.get().size {
            room.append(&hidden(blank()));
        }
        let scroll = gtk::ScrolledWindow::builder()
            .child(&self.rows)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .build();
        // What lies over the room is not measured.
        let overlay = gtk::Overlay::builder().child(&room).build();
        overlay.add_overlay(&scroll);
        overlay
    }

    /// Keeps the list as long as `owner`, where nothing else holds it.
    pub(super) fn keep_with(self: Rc<Self>, owner: &impl IsA<gtk::Widget>) {
        let kept = RefCell::new(Some(self));
        owner.connect_destroy(move |_| {
            kept.borrow_mut().take();
        });
    }

    /// Replaces the rows and stays on the page.
    pub(super) fn show(&self, rows: &[gtk::Widget]) {
        self.pager.set_total(rows.len());
        self.fill(rows);
    }

    /// Shows `text` instead of rows.
    pub(super) fn say(&self, text: &str) {
        self.pager.set_total(0);
        self.fill(&[text_row(text)]);
    }

    pub(super) fn go_to(&self, index: usize) {
        self.pager.go_to(index);
        self.show_page();
        let row = index % self.pager.place.get().size;
        let page = self.rows.visible_child();
        if let Some(row) = page.and_then(|page| page.observe_children().item(row as u32))
            && let Ok(row) = row.downcast::<gtk::Widget>()
            && self.blank.is_some()
        {
            scroll_to(&row);
        }
    }

    fn fill(&self, rows: &[gtk::Widget]) {
        while let Some(page) = self.rows.first_child() {
            self.rows.remove(&page);
        }
        let size = self.pager.place.get().size;
        for (index, rows) in rows.chunks(size).enumerate() {
            self.add_page(index, rows);
        }
        if rows.is_empty() {
            self.add_page(0, rows);
        }
        self.show_page();
    }

    fn add_page(&self, index: usize, rows: &[gtk::Widget]) {
        let page = gtk::Box::new(gtk::Orientation::Vertical, self.spacing);
        for row in rows {
            page.append(row);
        }
        self.rows.add_named(&page, Some(&index.to_string()));
    }

    fn show_page(&self) {
        let page = self.pager.place.get().page;
        self.rows.set_visible_child_name(&page.to_string());
    }
}

pub(super) fn text_row(text: &str) -> gtk::Widget {
    let label = gtk::Label::new(Some(text));
    label.add_css_class("project-hint");
    label.set_xalign(0.0);
    label.set_wrap(true);
    label.upcast()
}

/// Brings a row that was just added into view. It has its place after the next frame.
fn scroll_to(row: &gtk::Widget) {
    let is_laid_out = Cell::new(false);
    row.add_tick_callback(move |row, _| {
        if !is_laid_out.replace(true) {
            return glib::ControlFlow::Continue;
        }
        let viewport = row.ancestor(gtk::Viewport::static_type());
        if let Some(viewport) = viewport.and_downcast::<gtk::Viewport>() {
            viewport.scroll_to(row, None);
        }
        glib::ControlFlow::Break
    });
}

/// Takes its room without being seen, reached or read out.
fn hidden(row: gtk::Widget) -> gtk::Widget {
    row.set_opacity(0.0);
    row.set_sensitive(false);
    row.set_can_target(false);
    row.update_state(&[gtk::accessible::State::Hidden(true)]);
    row
}

#[cfg(test)]
mod tests;
