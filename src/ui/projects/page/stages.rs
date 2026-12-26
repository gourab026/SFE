// SPDX-License-Identifier: MIT

//! The steps the user named for the project, and the one it is at.

use std::rc::Rc;

use gtk::prelude::*;

use super::{Page, on_click};
use crate::{
    assets::icons,
    i18n::tr,
    services::projects::{Project, parse_stages},
    ui::{
        accessibility,
        controls::modal_layout,
        page_parts::{clear, label, link},
        projects::dialogs::{buffer_text, error_label, present, show_error, text_area},
    },
};

const SUGGESTED: [&str; 5] = ["Idea", "Plan", "Build", "Test", "Done"];

pub(super) fn show(page: &Rc<Page>, project: &Project) {
    clear(&page.stages);
    let weak = Rc::downgrade(page);
    if project.stages.is_empty() {
        let set = link("Set stages…");
        on_click(&set, &weak, edit);
        page.stages.append(&set);
        return;
    }
    let strip = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    strip.set_homogeneous(true);
    strip.set_hexpand(true);
    let mut first: Option<gtk::ToggleButton> = None;
    for (index, stage) in project.stages.iter().enumerate() {
        let button = stage_button(stage);
        button.set_group(first.as_ref());
        button.set_active(index == project.stage);
        first.get_or_insert_with(|| button.clone());
        let (page, strip_shown) = (weak.clone(), strip.downgrade());
        button.connect_toggled(move |button| {
            let (true, Some(page), Some(strip)) =
                (button.is_active(), page.upgrade(), strip_shown.upgrade())
            else {
                return;
            };
            mark_passed(&strip, index);
            page.edit_in_place(move |project| project.stage = index);
        });
        strip.append(&button);
    }
    mark_passed(&strip, project.stage);
    page.stages.append(&strip);
}

fn stage_button(name: &str) -> gtk::ToggleButton {
    let mark = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    mark.add_css_class("project-stage-mark");
    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
    content.append(&mark);
    content.append(&label(name, "project-stage-name"));
    let button = gtk::ToggleButton::builder()
        .child(&content)
        .has_frame(false)
        .build();
    button.add_css_class("project-stage");
    accessibility::set_label(&button, name);
    button
}

/// Marks the stages before `current` as behind the project.
fn mark_passed(strip: &gtk::Box, current: usize) {
    let stages = std::iter::successors(strip.first_child(), WidgetExt::next_sibling);
    for (index, stage) in stages.enumerate() {
        if index < current {
            stage.add_css_class("passed");
        } else {
            stage.remove_css_class("passed");
        }
    }
}

pub(super) fn edit(page: &Rc<Page>, button: &gtk::Button) {
    let Some(project) = page.project() else {
        return;
    };
    let layout = modal_layout(
        icons::ROUTE,
        &tr("Stages"),
        &tr("The steps this project goes through"),
        &tr("Save"),
    );
    let (scroll, text) = text_area(150);
    accessibility::set_label(&text, &tr("Stages"));
    let stages = if project.stages.is_empty() {
        SUGGESTED.map(tr).join("\n")
    } else {
        project.stages.join("\n")
    };
    text.buffer().set_text(&stages);
    layout.body.append(&scroll);
    let help = tr("Write two to seven, one to a line. Leave it empty for none.");
    layout.body.append(&super::hint(&help));
    let error = error_label(&layout.body);
    let Some(close) = present(button, &layout) else {
        return;
    };
    let page = Rc::downgrade(page);
    layout.confirm.connect_clicked(move |_| {
        let Some(stages) = parse_stages(&buffer_text(&text.buffer())) else {
            show_error(&error, "Write at least two stages and no more than seven");
            return;
        };
        if let Some(page) = page.upgrade() {
            page.edit(move |project| project.set_stages(stages));
        }
        close();
    });
}
