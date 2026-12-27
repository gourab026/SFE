// SPDX-License-Identifier: MIT

//! The parts of the card about one problem.

use gtk::{pango, prelude::*};

use super::{
    super::widgets,
    rows::Place,
    wording::{Package, code_in},
};
use crate::{
    assets::icons,
    i18n::{self, tr},
    ui::accessibility,
};

#[derive(Clone)]
pub(super) struct Parts {
    pub(super) summary: gtk::Box,
    /// Under the summary: the reason a suggestion gives, once it is loaded.
    pub(super) why: gtk::Box,
    pub(super) fix_part: gtk::Box,
    /// The heading of the fix, with room for its button.
    pub(super) fix_head: gtk::Box,
    pub(super) fix: gtk::Box,
    pub(super) places: gtk::Box,
}

impl Parts {
    pub(super) fn new(content: &gtk::Box) -> Self {
        let part = |spacing| {
            let part = gtk::Box::new(gtk::Orientation::Vertical, spacing);
            part.add_css_class("security-part");
            content.append(&part);
            part
        };
        let (summary, fix_part, places) = (part(10), part(10), part(6));
        let fix_head = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        fix_head.add_css_class("security-part-head");
        let heading = widgets::text(&tr("How to fix it"), "security-term");
        heading.set_hexpand(true);
        fix_head.append(&heading);
        let fix = gtk::Box::new(gtk::Orientation::Vertical, 8);
        fix_part.append(&fix_head);
        fix_part.append(&fix);
        Self {
            summary,
            why: gtk::Box::new(gtk::Orientation::Vertical, 0),
            fix_part,
            fix_head,
            fix,
            places,
        }
    }
}

pub(super) fn paragraph(text: &str, class: &str) -> gtk::Label {
    let label = widgets::text(text, class);
    label.set_max_width_chars(40);
    label
}

/// The installed version and the one that is fixed, or `None` when neither is known.
pub(super) fn versions(package: &Package<'_>) -> Option<gtk::Box> {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    row.add_css_class("security-versions");
    if let Some(installed) = package.installed {
        row.append(&version("Installed", installed, "security-version"));
    }
    if package.installed.is_some() && package.fixed.is_some() {
        let arrow = crate::assets::primary_icon(icons::ARROW_RIGHT, 16);
        arrow.set_valign(gtk::Align::Center);
        row.append(&arrow);
    }
    if let Some(fixed) = package.fixed {
        row.append(&version("Fixed in", fixed, "security-version-fixed"));
    }
    row.first_child().is_some().then_some(row)
}

fn version(name: &str, number: &str, class: &str) -> gtk::Box {
    let version = gtk::Box::new(gtk::Orientation::Vertical, 0);
    version.append(&widgets::text(&tr(name), "security-detail"));
    version.append(&widgets::text(number, class));
    version
}

/// Numbered when there are several.
pub(super) fn append_steps(parent: &gtk::Box, steps: &[&str]) {
    if let [step] = steps {
        return parent.append(&step_text(step));
    }
    for (number, step) in (1..).zip(steps) {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let mark = gtk::Label::new(Some(&i18n::integer(number)));
        mark.add_css_class("security-detail");
        mark.set_width_chars(2);
        mark.set_xalign(1.0);
        mark.set_valign(gtk::Align::Start);
        row.append(&mark);
        row.append(&step_text(step));
        parent.append(&row);
    }
}

/// Code is set apart with attributes, so nothing in the text can act as markup.
fn step_text(step: &str) -> gtk::Label {
    let (text, code) = code_in(step);
    let label = paragraph(&text, "security-body");
    label.set_hexpand(true);
    let attributes = pango::AttrList::new();
    for range in code {
        let (start, end) = (range.start as u32, range.end as u32);
        let family = pango::AttrString::new_family(crate::ui::theme::code_span_family());
        let weight = pango::AttrInt::new_weight(pango::Weight::Semibold);
        for mut attribute in [family.upcast(), weight.upcast()] {
            attribute.set_start_index(start);
            attribute.set_end_index(end);
            attributes.insert(attribute);
        }
    }
    label.set_attributes(Some(&attributes));
    label
}

/// Shows where the problem is. The caller decides what a click does.
pub(super) fn place_button(place: &Place) -> gtk::Button {
    let words = gtk::Box::new(gtk::Orientation::Vertical, 0);
    words.set_hexpand(true);
    words.set_valign(gtk::Align::Center);
    let name = gtk::Label::new(Some(&place.file));
    name.add_css_class("security-body");
    name.set_xalign(0.0);
    name.set_ellipsize(pango::EllipsizeMode::Middle);
    words.append(&name);
    if let Some(line) = place.line {
        let line = rust_i18n::t!("Line %{line}", line = line);
        words.append(&widgets::text(&line, "security-detail"));
    }
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.append(&crate::assets::primary_icon(icons::FILE_CODE, 20));
    row.append(&words);
    row.append(&crate::assets::primary_icon(icons::FOLDER_OPEN, 16));
    let button = gtk::Button::builder().child(&row).has_frame(false).build();
    button.add_css_class("security-place");
    accessibility::set_label(&button, &widgets::place(&place.file, place.line));
    button
}
