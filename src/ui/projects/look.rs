// SPDX-License-Identifier: MIT

//! A project's colour and icon, and the rows that choose them.

use gtk::prelude::*;

use crate::{
    assets::icons,
    services::{
        file_tags::TagColour,
        projects::{Project, Stage},
    },
    ui::{accessibility, settings::WrapRow, tag_colours},
};

/// Icons offered for projects, with the names they are announced by.
const ICONS: [(&str, &str); 14] = [
    ("strata-rocket", "Projects"),
    ("strata-briefcase", "Work"),
    ("strata-graduation-cap", "School"),
    (icons::HOME, "Home"),
    (icons::CODE_XML, "Code"),
    ("strata-paintbrush", "Art"),
    ("strata-camera", "Camera"),
    (icons::VIDEOS, "Videos"),
    (icons::MUSIC, "Music"),
    ("strata-book-open", "Books"),
    ("strata-wallet", "Finance"),
    ("strata-flask-conical", "Science"),
    ("strata-wrench", "Tools"),
    (icons::FOLDER, "Folder"),
];

fn colour(project: &Project) -> TagColour {
    TagColour::from_id(&project.colour).unwrap_or(TagColour::Blue)
}

fn icon_name(project: &Project) -> &'static str {
    ICONS
        .iter()
        .find(|(name, _)| *name == project.icon)
        .map_or(ICONS[0].0, |(name, _)| *name)
}

/// The icon of the project saved under `id`.
pub(crate) fn icon_name_of(id: &str) -> &'static str {
    super::find(id).map_or(ICONS[0].0, |project| icon_name(&project))
}

pub(crate) fn show_icon(image: &gtk::Image, project: &Project) {
    crate::assets::set_custom_colored_icon(
        image,
        icon_name(project),
        tag_colours::hex(colour(project)),
    );
}

/// The colour and icon rows of the project dialog.
pub(super) struct LookChooser {
    pub(super) colours: WrapRow,
    pub(super) icons: WrapRow,
    colour_buttons: Vec<(gtk::ToggleButton, TagColour)>,
    icon_buttons: Vec<(gtk::ToggleButton, &'static str)>,
}

impl LookChooser {
    pub(super) fn new(project: &Project) -> Self {
        let colours = WrapRow::new(6);
        let chosen = colour(project);
        let mut colour_buttons: Vec<(gtk::ToggleButton, TagColour)> = Vec::new();
        for colour in TagColour::ALL {
            let button = choice(&colour_dot(Some(colour)), colour.name());
            button.set_group(colour_buttons.first().map(|(first, _)| first));
            button.set_active(colour == chosen);
            colours.append(&button);
            colour_buttons.push((button, colour));
        }
        let icons = WrapRow::new(6);
        let chosen = icon_name(project);
        let mut icon_buttons: Vec<(gtk::ToggleButton, &'static str)> = Vec::new();
        for (name, label) in ICONS {
            let button = choice(&crate::assets::primary_icon(name, 18), label);
            button.set_group(icon_buttons.first().map(|(first, _)| first));
            button.set_active(name == chosen);
            icons.append(&button);
            icon_buttons.push((button, name));
        }
        Self {
            colours,
            icons,
            colour_buttons,
            icon_buttons,
        }
    }

    /// The chosen colour id and icon name.
    pub(super) fn chosen(&self) -> (String, String) {
        let colour = self
            .colour_buttons
            .iter()
            .find(|(button, _)| button.is_active())
            .map_or(TagColour::Blue, |(_, colour)| *colour);
        let icon = self
            .icon_buttons
            .iter()
            .find(|(button, _)| button.is_active())
            .map_or(ICONS[0].0, |(_, name)| *name);
        (colour.id().to_owned(), icon.to_owned())
    }
}

/// A dot in `colour`, or in the theme's own.
pub(super) fn colour_dot(colour: Option<TagColour>) -> gtk::Box {
    let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    dot.set_halign(gtk::Align::Center);
    dot.set_valign(gtk::Align::Center);
    show_colour(&dot, colour);
    dot
}

pub(super) fn show_colour(dot: &gtk::Box, colour: Option<TagColour>) {
    let class = colour.map_or("tag-theme".to_owned(), |colour| {
        format!("tag-{}", colour.id())
    });
    dot.set_css_classes(&["tag-dot", &class]);
}

/// A stage's part of the line that shows how far a project is.
pub(super) fn stage_mark(stage: &Stage) -> gtk::Box {
    let mark = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    mark.add_css_class("project-stage-mark");
    if let Some(colour) = TagColour::from_id(&stage.colour) {
        mark.add_css_class("coloured");
        mark.add_css_class(&format!("tag-{}", colour.id()));
    }
    mark
}

pub(super) fn choice(child: &impl IsA<gtk::Widget>, label: &str) -> gtk::ToggleButton {
    child.set_halign(gtk::Align::Center);
    child.set_valign(gtk::Align::Center);
    let button = gtk::ToggleButton::builder().child(child).build();
    button.add_css_class("project-choice");
    accessibility::set_tooltip_and_label(&button, &crate::i18n::tr(label));
    button
}
