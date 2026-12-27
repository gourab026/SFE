// SPDX-License-Identifier: MIT

//! Choosing a project from the keyboard, for the project shortcuts.

use gtk::prelude::*;

use super::{
    choice_list::{Choice, ChoiceList},
    dialogs::present,
    look::show_icon,
};
use crate::{assets::icons, i18n::tr, services::projects::Project, ui::controls::modal_layout};

/// The dialog's title and button for what the chosen project is for.
pub(crate) struct Purpose {
    pub(crate) title: &'static str,
    pub(crate) confirm: &'static str,
}

/// Lists every project with a search field; Enter or a double click picks one.
pub(crate) fn choose(
    anchor: &impl IsA<gtk::Widget>,
    purpose: &Purpose,
    chosen: impl Fn(&Project) + 'static,
) {
    let layout = modal_layout(
        icons::FOLDER_PLUS,
        &tr(purpose.title),
        &tr("Type to find a project by name"),
        &tr(purpose.confirm),
    );
    layout.content.add_css_class("open-with-dialog");
    layout.content.set_size_request(440, 530);
    let projects = super::all();
    let choices: Vec<_> = projects.iter().map(choice).collect();
    let list = ChoiceList::new(&layout, "Projects", "Search projects…", &choices);
    let Some(close) = present(anchor, &layout) else {
        return;
    };
    list.focus_search();
    layout.confirm.connect_clicked(move |_| {
        let project = list.selected().and_then(|index| projects.get(index));
        let project = project.cloned();
        close();
        if let Some(project) = project {
            chosen(&project);
        }
    });
}

fn choice(project: &Project) -> Choice {
    let icon = gtk::Image::new();
    icon.set_pixel_size(crate::assets::fixed_icon_px(22));
    show_icon(&icon, project);
    Choice {
        icon,
        name: project.name.clone(),
        keywords: String::new(),
    }
}
