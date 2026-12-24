// SPDX-License-Identifier: MIT

use std::{cell::RefCell, rc::Rc};

use gtk::{glib, prelude::*};

use super::model::{Row, RowIcon, RowRun, matched_ranges};
use crate::{
    assets::{self, icons},
    i18n::tr,
    ui::{
        accessibility,
        keys::{
            Keys,
            bindings::{DOWN, ENTER, ESCAPE, LEFT, RIGHT, UP},
            shown,
        },
        shortcut_reference::{follow_keys, with_keys},
    },
};

const WIDTH: i32 = 640;
const LIST_HEIGHT: i32 = 420;
const ICON_PX: i32 = 16;

pub(super) type Headings = Rc<RefCell<Vec<Option<String>>>>;

/// The panel's widgets, before the menu's state takes them over.
pub(super) struct Widgets {
    pub layer: gtk::Box,
    pub panel: gtk::Box,
    pub path: gtk::Label,
    pub field: gtk::Entry,
    pub status: gtk::Label,
    pub list: gtk::ListBox,
    pub scroller: gtk::ScrolledWindow,
    pub hints: Hints,
    /// The heading above each row, by position.
    pub headings: Headings,
}

impl Widgets {
    pub(super) fn build() -> Self {
        let layer = layer();
        let panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
        panel.add_css_class("search-dialog");
        panel.add_css_class("quick-menu");
        panel.set_halign(gtk::Align::Center);
        panel.set_size_request(WIDTH, -1);
        panel.set_vexpand(false);
        panel.set_overflow(gtk::Overflow::Hidden);

        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        bar.add_css_class("search-bar");
        bar.append(&assets::primary_icon(icons::SEARCH, 20));
        let path = gtk::Label::new(None);
        path.add_css_class("quick-menu-path");
        path.set_ellipsize(gtk::pango::EllipsizeMode::Start);
        path.set_visible(false);
        bar.append(&path);
        let field = gtk::Entry::builder().hexpand(true).build();
        field.add_css_class("search-field");
        bar.append(&field);
        panel.append(&bar);

        let status = gtk::Label::new(Some(&tr("Nothing found.")));
        status.add_css_class("quick-menu-status");
        status.set_wrap(true);
        status.set_xalign(0.0);
        status.set_visible(false);
        panel.append(&status);
        let headings = Headings::default();
        let list = list(&headings);
        let scroller = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::Automatic)
            .propagate_natural_height(true)
            .max_content_height(LIST_HEIGHT)
            .child(&list)
            .build();
        scroller.add_css_class("search-results-scroll");
        panel.append(&scroller);
        let hints = Hints::build();
        panel.append(&hints.footer);

        crate::ui::modal::layout::install(&layer, &panel);
        // Results come and go, so the panel grows downwards from a fixed top.
        if let Some(space) = panel.parent() {
            space.set_valign(gtk::Align::Start);
        }
        Self {
            layer,
            panel,
            path,
            field,
            status,
            list,
            scroller,
            hints,
            headings,
        }
    }
}

fn layer() -> gtk::Box {
    let layer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    layer.add_css_class("search-backdrop");
    layer.add_css_class("app-modal-layer");
    layer.set_hexpand(true);
    layer.set_vexpand(true);
    layer.set_focusable(true);
    layer.set_visible(false);
    layer
}

fn list(headings: &Headings) -> gtk::ListBox {
    let list = gtk::ListBox::new();
    list.add_css_class("search-results");
    list.set_selection_mode(gtk::SelectionMode::Single);
    list.set_activate_on_single_click(true);
    accessibility::set_label(&list, &tr("Quick menu"));
    let headings = headings.clone();
    list.set_header_func(move |row, _| {
        let heading = usize::try_from(row.index())
            .ok()
            .and_then(|index| headings.borrow().get(index).cloned().flatten());
        let header = heading.map(|heading| {
            let label = gtk::Label::new(Some(&heading));
            label.add_css_class("search-results-heading");
            label.set_xalign(0.0);
            label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
            label
        });
        row.set_header(header.as_ref());
    });
    list
}

/// What the keys do with the selected row.
pub(super) struct Hints {
    footer: gtk::Box,
    run: gtk::Label,
    switch: gtk::Label,
    inside: gtk::Label,
    back: gtk::Label,
}

impl Hints {
    fn build() -> Self {
        let footer = gtk::Box::new(gtk::Orientation::Horizontal, 18);
        footer.add_css_class("search-footer");
        let hint = |message: &'static str, keys: Keys| {
            let label = gtk::Label::new(None);
            label.add_css_class("search-hint");
            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            follow_keys(&label, move |label| {
                label.set_text(&with_keys(message, keys));
            });
            footer.append(&label);
            label
        };
        hint(
            "%{keys}  navigate",
            Keys::Any(shown![UP.alternate(0), DOWN.alternate(0)]),
        );
        let run = hint("%{keys}  run", Keys::One(ENTER.shown()));
        let switch = hint("%{keys}  switch", Keys::One(ENTER.shown()));
        let inside = hint("%{keys}  look inside", Keys::One(RIGHT.shown()));
        let back = hint("%{keys}  go back", Keys::One(LEFT.shown()));
        hint("%{keys}  close", Keys::One(ESCAPE.shown()));
        Self {
            footer,
            run,
            switch,
            inside,
            back,
        }
    }

    pub(super) fn show(&self, selected: Option<&Row>, inside_level: bool) {
        let run = selected.map(|row| &row.run);
        self.run
            .set_visible(matches!(run, Some(RowRun::Command(_))));
        self.switch
            .set_visible(matches!(run, Some(RowRun::Change(_))));
        self.inside
            .set_visible(matches!(run, Some(RowRun::Open(_))));
        self.back.set_visible(inside_level);
    }
}

/// `query` marks the letters that were found; `icons` is off inside a level of text rows.
pub(super) fn row_widget(row: &Row, query: &str, icons: bool) -> gtk::ListBoxRow {
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    if icons {
        content.append(&icon(row));
    }
    let label = text(None, "quick-menu-label");
    label.set_markup(&marked(&row.label, query));
    content.append(&label);
    let detail = text(Some(&row.detail), "search-result-path");
    detail.set_hexpand(true);
    detail.set_width_chars(1);
    content.append(&detail);
    if let Some(value) = &row.value {
        content.append(&text(Some(value), "quick-menu-value"));
    }
    if !row.keys.is_empty() {
        content.append(&text(Some(&row.keys), "quick-menu-keys"));
    }
    if matches!(row.run, RowRun::Open(_)) {
        content.append(&assets::primary_icon(icons::CHEVRON_RIGHT, ICON_PX));
    } else if row.ticked == Some(true) {
        content.append(&assets::primary_icon(icons::CHECK, ICON_PX));
    }

    let widget = gtk::ListBoxRow::new();
    widget.add_css_class("search-result");
    if row.danger {
        widget.add_css_class("danger");
    }
    widget.set_child(Some(&content));
    accessibility::set_label(&widget, &spoken(row));
    widget
}

/// The row as a screen reader says it.
pub(super) fn spoken(row: &Row) -> String {
    let ticked = match row.ticked {
        Some(true) => tr("Selected"),
        _ => String::new(),
    };
    [
        row.label.as_str(),
        &ticked,
        row.value.as_deref().unwrap_or_default(),
        &row.detail,
        &row.keys,
    ]
    .into_iter()
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join(", ")
}

fn text(text: Option<&str>, class: &str) -> gtk::Label {
    let label = gtk::Label::new(text);
    label.add_css_class(class);
    label.set_xalign(0.0);
    label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    label
}

fn icon(row: &Row) -> gtk::Image {
    match &row.icon {
        RowIcon::None => assets::blank_icon(ICON_PX),
        RowIcon::Named(name) if row.danger => assets::danger_icon(name, ICON_PX),
        RowIcon::Named(name) => assets::primary_icon(name, ICON_PX),
        RowIcon::Tinted(name, color) => {
            let image = assets::blank_icon(ICON_PX);
            assets::set_custom_colored_icon(&image, name, color);
            image
        }
        RowIcon::Given(icon) => given_icon(icon, row.danger),
    }
}

/// A menu names its bundled icons, or carries them already drawn.
fn given_icon(icon: &gtk::gio::Icon, danger: bool) -> gtk::Image {
    let bundled = icon
        .downcast_ref::<gtk::gio::ThemedIcon>()
        .and_then(|icon| icon.names().into_iter().next())
        .filter(|name| name.starts_with("strata-"));
    match bundled {
        Some(name) if danger => assets::danger_icon(&name, ICON_PX),
        Some(name) => assets::primary_icon(&name, ICON_PX),
        None => {
            let image = gtk::Image::from_gicon(icon);
            image.set_pixel_size(ICON_PX);
            image
        }
    }
}

fn marked(label: &str, query: &str) -> String {
    let color = assets::primary_icon_color();
    let mut markup = String::new();
    let mut done = 0;
    for (start, end) in matched_ranges(label, query) {
        markup.push_str(&glib::markup_escape_text(&label[done..start]));
        markup.push_str(&format!(
            "<span weight=\"bold\" foreground=\"{color}\">{}</span>",
            glib::markup_escape_text(&label[start..end])
        ));
        done = end;
    }
    markup.push_str(&glib::markup_escape_text(&label[done..]));
    markup
}
