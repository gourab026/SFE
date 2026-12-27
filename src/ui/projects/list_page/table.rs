// SPDX-License-Identifier: MIT

//! One line for each project, with the same columns in all of them.

use gtk::prelude::*;

use crate::{
    i18n::{self, tr},
    services::projects::{Activity, Project},
    ui::{
        accessibility,
        days::today,
        modified_date::set_preferred_date,
        page_parts::{clear, label},
        projects::{chart, look},
    },
};

const ICON_SIZE: i32 = 20;
const COLUMNS: [(&str, i32); 6] = [
    ("Project", 150),
    ("Stage", 90),
    ("Last 30 days", 120),
    ("Next on the checklist", 120),
    ("Changed", 80),
    ("Size", 60),
];
/// The columns that take the room that is left.
const WIDE: [usize; 2] = [0, 3];

/// Keeps the cells of a column equally wide.
pub(super) struct Columns([gtk::SizeGroup; COLUMNS.len()]);

pub(super) struct Row {
    pub(super) id: String,
    pub(super) button: gtk::Button,
    days: gtk::Box,
    changed: gtk::Label,
    size: gtk::Label,
}

impl Default for Columns {
    fn default() -> Self {
        Self(std::array::from_fn(|_| {
            gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal)
        }))
    }
}

impl Columns {
    fn line(&self, cells: [gtk::Widget; COLUMNS.len()]) -> gtk::Box {
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        for (index, cell) in cells.iter().enumerate() {
            cell.set_width_request(COLUMNS[index].1);
            cell.set_hexpand(WIDE.contains(&index));
            self.0[index].add_widget(cell);
            line.append(cell);
        }
        line
    }

    pub(super) fn heading(&self) -> gtk::Box {
        let line = self.line(COLUMNS.map(|(name, _)| label(&tr(name), "overview-note").upcast()));
        line.add_css_class("project-table-heading");
        line
    }

    pub(super) fn row(&self, project: &Project) -> Row {
        let next = project.next_task().map_or("", |task| task.text.as_str());
        let days = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let [changed, size] = ["project-row-detail"; 2].map(|class| label("", class));
        let line = self.line([
            name_cell(project).upcast(),
            stage_cell(project).upcast(),
            days.clone().upcast(),
            label(next, "project-row-name").upcast(),
            changed.clone().upcast(),
            size.clone().upcast(),
        ]);
        let button = gtk::Button::builder().child(&line).has_frame(false).build();
        button.add_css_class("project-row-main");
        button.add_css_class("overview-row");
        let stage = project.stages.get(project.stage);
        let told = [Some(&project.name), stage].into_iter().flatten().cloned();
        accessibility::set_label(&button, &i18n::list(told));
        Row {
            id: project.id.clone(),
            button,
            days,
            changed,
            size,
        }
    }
}

impl Row {
    /// Nothing is shown before the project was measured for the first time.
    pub(super) fn show(&self, activity: &Activity) {
        clear(&self.days);
        if activity.measured == 0 {
            return;
        }
        let bars = chart::small(&activity.until(today()));
        bars.set_hexpand(true);
        self.days.append(&bars);
        set_preferred_date(&self.changed, activity.last_changed, "");
        self.size.set_text(&i18n::file_size(activity.bytes));
    }
}

fn name_cell(project: &Project) -> gtk::Box {
    let icon = crate::assets::blank_icon(ICON_SIZE);
    look::show_icon(&icon, project);
    let cell = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    cell.append(&icon);
    cell.append(&label(&project.name, "project-row-name"));
    cell
}

fn stage_cell(project: &Project) -> gtk::Box {
    let cell = gtk::Box::new(gtk::Orientation::Vertical, 5);
    cell.set_valign(gtk::Align::Center);
    let Some(name) = project.stages.get(project.stage) else {
        return cell;
    };
    let marks = gtk::Box::new(gtk::Orientation::Horizontal, 3);
    marks.set_homogeneous(true);
    for index in 0..project.stages.len() {
        let mark = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        mark.add_css_class("project-stage-mark");
        if index <= project.stage {
            mark.add_css_class(if index == project.stage {
                "current"
            } else {
                "passed"
            });
        }
        marks.append(&mark);
    }
    cell.append(&marks);
    cell.append(&label(name, "project-row-detail"));
    cell
}
