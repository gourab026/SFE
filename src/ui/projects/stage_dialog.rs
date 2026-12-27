// SPDX-License-Identifier: MIT

//! The dialog that names a project's stages and gives each a colour.

use std::{cell::Cell, rc::Rc};

use gtk::prelude::*;

use super::{
    dialogs::{error_label, present, show_error},
    look::{choice, colour_dot, show_colour},
};
use crate::{
    assets::icons,
    i18n::{self, tr},
    services::{
        file_tags::TagColour,
        projects::{MAX_STAGE_CHARS, Project, STAGES, Stage, clean_stages},
    },
    ui::{
        accessibility,
        controls::{form_entry, modal_layout, pane_header_action},
    },
};

const SUGGESTED: [&str; 5] = ["Idea", "Plan", "Build", "Test", "Done"];

/// One stage that can be filled in. A row without a name is left out.
struct Row {
    name: gtk::Entry,
    dot: gtk::Box,
    button: gtk::MenuButton,
    colour: Cell<Option<TagColour>>,
}

pub(super) fn show(
    anchor: &impl IsA<gtk::Widget>,
    project: &Project,
    save: impl Fn(Vec<Stage>) + 'static,
) {
    let layout = modal_layout(
        icons::ROUTE,
        &tr("Stages"),
        &tr("The steps this project goes through"),
        &tr("Save"),
    );
    let rows = append_rows(&layout.body, project);
    let help = tr("Name two to seven, in order. Leave all empty for none.");
    let help = gtk::Label::builder()
        .label(help)
        .xalign(0.0)
        .wrap(true)
        .build();
    help.add_css_class("project-hint");
    layout.body.append(&help);
    let error = error_label(&layout.body);
    let Some(close) = present(anchor, &layout) else {
        return;
    };
    layout.confirm.connect_clicked(move |_| {
        let Some(stages) = clean_stages(rows.iter().map(|row| row.stage())) else {
            show_error(&error, "Write at least two stages and no more than seven");
            return;
        };
        save(stages);
        close();
    });
}

fn append_rows(body: &gtk::Box, project: &Project) -> Vec<Rc<Row>> {
    let mut stages = project.staged();
    if stages.is_empty() {
        stages.extend(SUGGESTED.map(|name| Stage {
            name: tr(name),
            ..Stage::default()
        }));
    }
    stages.resize(*STAGES.end(), Stage::default());
    let list = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let mut rows: Vec<Rc<Row>> = Vec::new();
    for stage in &stages {
        let row = Row::new(stage);
        list.append(&row.widget(rows.last()));
        rows.push(row);
    }
    body.append(&list);
    rows
}

impl Row {
    fn new(stage: &Stage) -> Rc<Self> {
        let name = form_entry();
        name.set_hexpand(true);
        name.set_max_length(MAX_STAGE_CHARS as i32);
        name.set_text(&stage.name);
        accessibility::set_label(&name, &tr("Stage"));
        let dot = colour_dot(None);
        let button = gtk::MenuButton::builder()
            .child(&dot)
            .valign(gtk::Align::Center)
            .build();
        button.add_css_class("project-colour");
        let row = Rc::new(Self {
            name,
            dot,
            button,
            colour: Cell::default(),
        });
        row.set_colour(TagColour::from_id(&stage.colour));
        let popover = gtk::Popover::builder().has_arrow(false).build();
        popover.add_css_class("folder-context-popover");
        row.button.set_popover(Some(&popover));
        let weak = Rc::downgrade(&row);
        row.button.set_create_popup_func(move |button| {
            if let (Some(row), Some(popover)) = (weak.upgrade(), button.popover()) {
                popover.set_child(Some(&row.colours(&popover)));
            }
        });
        row
    }

    /// The theme's own colour, then the others.
    fn colours(self: &Rc<Self>, popover: &gtk::Popover) -> gtk::Box {
        let choices = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        let colours = [None].into_iter().chain(TagColour::ALL.map(Some));
        let mut first: Option<gtk::ToggleButton> = None;
        for colour in colours {
            let button = choice(&colour_dot(colour), colour_name(colour));
            button.set_group(first.as_ref());
            button.set_active(colour == self.colour.get());
            first.get_or_insert_with(|| button.clone());
            let (row, popover) = (Rc::downgrade(self), popover.downgrade());
            button.connect_clicked(move |_| {
                if let Some(row) = row.upgrade() {
                    row.set_colour(colour);
                }
                if let Some(popover) = popover.upgrade() {
                    popover.popdown();
                }
            });
            choices.append(&button);
        }
        choices
    }

    fn set_colour(&self, colour: Option<TagColour>) {
        self.colour.set(colour);
        show_colour(&self.dot, colour);
        let told = i18n::list([tr("Color"), tr(colour_name(colour))]);
        accessibility::set_tooltip_and_label(&self.button, &told);
    }

    fn widget(self: &Rc<Self>, above: Option<&Rc<Self>>) -> gtk::Box {
        let up = gtk::Button::builder()
            .child(&crate::assets::primary_icon(icons::ARROW_UP, 14))
            .has_frame(false)
            .sensitive(above.is_some())
            .build();
        pane_header_action(&up);
        accessibility::set_tooltip_and_label(&up, &tr("Move up"));
        if let Some(above) = above {
            let (row, above) = (Rc::downgrade(self), Rc::downgrade(above));
            up.connect_clicked(move |_| {
                if let (Some(row), Some(above)) = (row.upgrade(), above.upgrade()) {
                    row.trade_places(&above);
                }
            });
        }
        let widget = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        widget.append(&self.button);
        widget.append(&self.name);
        widget.append(&up);
        widget
    }

    fn trade_places(&self, other: &Self) {
        let (name, colour) = (self.name.text(), self.colour.get());
        self.name.set_text(&other.name.text());
        self.set_colour(other.colour.get());
        other.name.set_text(&name);
        other.set_colour(colour);
    }

    fn stage(&self) -> Stage {
        let colour = self.colour.get().map_or("", TagColour::id);
        Stage {
            name: self.name.text().into(),
            colour: colour.to_owned(),
        }
    }
}

fn colour_name(colour: Option<TagColour>) -> &'static str {
    colour.map_or("Theme color", TagColour::name)
}
