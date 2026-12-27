// SPDX-License-Identifier: MIT

//! The steps the user named for the project, and the one it is at.

use std::rc::Rc;

use gtk::prelude::*;

use super::{Page, on_click};
use crate::{
    services::projects::{Project, Stage},
    ui::{
        accessibility,
        page_parts::{clear, label, link},
        projects::{look::stage_mark, stage_dialog},
    },
};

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
    for (index, stage) in project.staged().iter().enumerate() {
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

fn stage_button(stage: &Stage) -> gtk::ToggleButton {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 6);
    content.append(&stage_mark(stage));
    content.append(&label(&stage.name, "project-stage-name"));
    let button = gtk::ToggleButton::builder()
        .child(&content)
        .has_frame(false)
        .build();
    button.add_css_class("project-stage");
    accessibility::set_label(&button, &stage.name);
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
    let page = Rc::downgrade(page);
    stage_dialog::show(button, &project, move |stages| {
        if let Some(page) = page.upgrade() {
            page.edit(move |project| project.set_stages(stages));
        }
    });
}
