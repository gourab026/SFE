// SPDX-License-Identifier: MIT

//! The lines on screen. Only those in sight have widgets.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ops::Range,
    path::Path,
    rc::{Rc, Weak},
};

use gtk::{gio, glib, prelude::*};

use super::{Git, Row, Ticked, colours::Colours, lines::RowKind};
use crate::{
    i18n::tr,
    services::git::LineKind,
    ui::{accessibility, controls::form_check_button},
};

const CLASSES: [&str; 7] = [
    "block", "added", "removed", "same", "mine", "theirs", "result",
];
const NUMBER_CHARS: i32 = 4;
const MOST_BLOCK_CHARS: i32 = 40;

type Shown = Rc<RefCell<HashMap<gtk::ListItem, Rc<Line>>>>;
type Painted = Rc<RefCell<Option<Colours>>>;

pub(in crate::ui::projects::git) struct Rows {
    pub(in crate::ui::projects::git) list: gtk::ListView,
    model: gio::ListStore,
    shown: Shown,
    colours: Painted,
}

/// The widgets of one row, used again for other lines while scrolling.
struct Line {
    widget: gtk::Box,
    check: gtk::CheckButton,
    old: gtk::Label,
    new: gtk::Label,
    sign: gtk::Label,
    text: gtk::Label,
    discard: gtk::Button,
    has_ticks: bool,
    covers: RefCell<Range<usize>>,
    /// The tick is being set to what is wanted, not by the user.
    showing: Cell<bool>,
}

impl Rows {
    /// Without `ticks` the lines are only for reading.
    pub(in crate::ui::projects::git) fn new(git: &Weak<Git>, ticks: bool) -> Self {
        let model = gio::ListStore::new::<glib::BoxedAnyObject>();
        let shown = Shown::default();
        let colours = Painted::default();
        let selection = gtk::NoSelection::new(Some(model.clone()));
        let list = gtk::ListView::new(Some(selection), Some(factory(git, &shown, &colours, ticks)));
        list.add_css_class("git-lines");
        accessibility::set_label(&list, &tr("Changed lines"));
        let (weak, lines) = (git.clone(), model.clone());
        list.connect_activate(move |_, position| {
            let row = lines.item(position).and_downcast::<glib::BoxedAnyObject>();
            if let (Some(git), Some(row)) = (weak.upgrade(), row) {
                let covers = row.borrow::<Row>().covers.clone();
                git.diff.toggle(&git, &covers);
            }
        });
        Self {
            list,
            model,
            shown,
            colours,
        }
    }

    /// The name of the file at `path` says how its code is coloured.
    pub(in crate::ui::projects::git) fn show(&self, rows: Vec<Row>, path: &Path) {
        let colours = Colours::new(&rows, path);
        let (shown, painted) = (Rc::downgrade(&self.shown), Rc::downgrade(&self.colours));
        colours.connect_theme_changed(move || {
            let (shown, painted) = (shown.clone(), painted.clone());
            // The widgets know the new colours only after this.
            glib::idle_add_local_once(move || {
                if let (Some(shown), Some(painted)) = (shown.upgrade(), painted.upgrade()) {
                    for (item, line) in shown.borrow().iter() {
                        line.paint(painted.borrow().as_ref(), item.position());
                    }
                }
            });
        });
        self.colours.replace(Some(colours));
        let rows: Vec<_> = rows.into_iter().map(glib::BoxedAnyObject::new).collect();
        self.model.splice(0, self.model.n_items(), &rows);
    }

    pub(super) fn show_ticks(&self, ticked: impl Fn(&Range<usize>) -> Option<Ticked>) {
        for line in self.shown.borrow().values() {
            line.show_tick(ticked(&line.covers.borrow()));
        }
    }
}

fn factory(
    git: &Weak<Git>,
    shown: &Shown,
    colours: &Painted,
    ticks: bool,
) -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    let (weak, lines) = (git.clone(), shown.clone());
    factory.connect_setup(move |_, item| {
        if let Some(item) = item.downcast_ref::<gtk::ListItem>() {
            let line = Line::new(&weak, ticks);
            item.set_child(Some(&line.widget));
            lines.borrow_mut().insert(item.clone(), line);
        }
    });
    let (weak, lines, colours) = (git.clone(), shown.clone(), colours.clone());
    factory.connect_bind(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let line = lines.borrow().get(item).cloned();
        let row = item.item().and_downcast::<glib::BoxedAnyObject>();
        if let (Some(line), Some(row), Some(git)) = (line, row, weak.upgrade()) {
            let row = row.borrow::<Row>();
            line.show(&row);
            line.paint(colours.borrow().as_ref(), item.position());
            if ticks {
                line.show_tick(git.diff.ticked(&row.covers));
            }
            item.set_activatable(ticks && !row.covers.is_empty());
            item.set_accessible_label(&row.text);
        }
    });
    let lines = shown.clone();
    factory.connect_teardown(move |_, item| {
        if let Some(item) = item.downcast_ref::<gtk::ListItem>() {
            item.set_child(None::<&gtk::Widget>);
            lines.borrow_mut().remove(item);
        }
    });
    factory
}

impl Line {
    fn new(git: &Weak<Git>, ticks: bool) -> Rc<Self> {
        let cell = |class: &str| {
            let label = gtk::Label::new(None);
            label.add_css_class(class);
            label.add_css_class("monospace");
            label
        };
        let [old, new] = [cell("git-line-number"), cell("git-line-number")];
        for number in [&old, &new] {
            number.set_xalign(1.0);
            number.set_width_chars(NUMBER_CHARS);
        }
        let check = form_check_button("");
        check.set_focusable(false);
        let text = cell("git-line-text");
        text.set_xalign(0.0);
        text.set_hexpand(true);
        let discard = super::action("Discard block");
        let line = Rc::new(Self {
            widget: gtk::Box::new(gtk::Orientation::Horizontal, 6),
            check,
            old,
            new,
            sign: cell("git-sign"),
            text,
            discard,
            has_ticks: ticks,
            covers: RefCell::new(0..0),
            showing: Cell::default(),
        });
        line.widget.add_css_class("git-line");
        line.sign.set_width_chars(1);
        line.check.set_visible(ticks);
        line.widget.append(&line.check);
        for label in [&line.old, &line.new, &line.sign, &line.text] {
            line.widget.append(label);
        }
        line.widget.append(&line.discard);
        line.follow(git);
        line
    }

    fn follow(self: &Rc<Self>, git: &Weak<Git>) {
        let (weak, line) = (git.clone(), Rc::downgrade(self));
        self.check.connect_toggled(move |_| {
            if let (Some(git), Some(line)) = (weak.upgrade(), line.upgrade())
                && !line.showing.get()
            {
                let covers = line.covers.borrow().clone();
                git.diff.toggle(&git, &covers);
            }
        });
        let (weak, line) = (git.clone(), Rc::downgrade(self));
        self.discard.connect_clicked(move |_| {
            if let (Some(git), Some(line)) = (weak.upgrade(), line.upgrade()) {
                let covers = line.covers.borrow().clone();
                git.diff.discard(&git, &covers);
            }
        });
    }

    fn show(&self, row: &Row) {
        self.covers.replace(row.covers.clone());
        self.text.set_text(&row.text);
        let (class, sign, old, new) = match row.kind {
            RowKind::Block => (CLASSES[0], "", None, None),
            RowKind::Line { kind, old, new } => {
                let (class, sign) = match kind {
                    LineKind::Added => (CLASSES[1], "+"),
                    LineKind::Removed => (CLASSES[2], "−"),
                    LineKind::Same => (CLASSES[3], ""),
                };
                (class, sign, old, new)
            }
            RowKind::Plain { number, class } => (class, "", None, Some(number)),
        };
        for other in CLASSES {
            self.widget.remove_css_class(other);
        }
        self.widget.add_css_class(class);
        let is_block = row.kind == RowKind::Block;
        let is_plain = matches!(row.kind, RowKind::Plain { .. });
        self.new.set_visible(!is_block);
        // The row is as wide as the longest line, so a button at its end can be out of sight.
        self.text.set_hexpand(!is_block);
        let (cut, most) = if is_block {
            (gtk::pango::EllipsizeMode::End, MOST_BLOCK_CHARS)
        } else {
            (gtk::pango::EllipsizeMode::None, -1)
        };
        self.text.set_ellipsize(cut);
        self.text.set_max_width_chars(most);
        for label in [&self.old, &self.sign] {
            label.set_visible(!is_block && !is_plain);
        }
        self.discard.set_visible(is_block && self.has_ticks);
        self.sign.set_text(sign);
        for (label, number) in [(&self.old, old), (&self.new, new)] {
            label.set_text(&number.map(|number| number.to_string()).unwrap_or_default());
        }
        let name = if is_block {
            "Select block"
        } else {
            "Select line"
        };
        accessibility::set_label(&self.check, &tr(name));
    }

    fn paint(&self, colours: Option<&Colours>, position: u32) {
        let index = usize::try_from(position).unwrap_or(usize::MAX);
        let list = colours.and_then(|colours| colours.of(index, self.text.upcast_ref()));
        self.text.set_attributes(list.as_ref());
    }

    fn show_tick(&self, ticked: Option<Ticked>) {
        self.showing.set(true);
        ticked.unwrap_or(Ticked::None).show_on(&self.check);
        self.showing.set(false);
        // It keeps its room, so the code beside it stays in line.
        self.check
            .set_opacity(f64::from(u8::from(ticked.is_some())));
        self.check.set_sensitive(ticked.is_some());
    }
}
