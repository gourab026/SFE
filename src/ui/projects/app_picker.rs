// SPDX-License-Identifier: MIT

//! Choosing an installed app to keep in a project.

use gtk::{gio, prelude::*};

use super::{
    choice_list::{Choice, ChoiceList},
    dialogs::present,
};
use crate::{assets::icons, i18n::tr, services::projects::Item, ui::controls::modal_layout};

pub(super) fn show(anchor: &impl IsA<gtk::Widget>, project: &str) {
    let layout = modal_layout(
        icons::APP_WINDOW,
        &tr("Add an app"),
        &tr("It can start together with the project"),
        &tr("Add"),
    );
    layout.content.add_css_class("open-with-dialog");
    layout.content.set_size_request(480, 530);
    let apps = installed();
    let choices: Vec<_> = apps.iter().map(App::choice).collect();
    let list = ChoiceList::new(&layout, "Applications", "Search applications…", &choices);
    let Some(close) = present(anchor, &layout) else {
        return;
    };
    list.focus_search();
    let (anchor, project) = (anchor.as_ref().downgrade(), project.to_owned());
    layout.confirm.connect_clicked(move |_| {
        let app = list.selected().and_then(|index| apps.get(index));
        if let (Some(app), Some(anchor)) = (app, anchor.upgrade()) {
            let item = Item::app(app.id.clone(), app.name.clone());
            super::add_items(&anchor, &project, vec![item]);
        }
        close();
    });
}

struct App {
    id: String,
    name: String,
    info: gio::AppInfo,
}

impl App {
    fn choice(&self) -> Choice {
        Choice {
            icon: app_icon(&self.info),
            name: self.name.clone(),
            keywords: self.id.clone(),
        }
    }
}

fn installed() -> Vec<App> {
    let mut apps: Vec<_> = gio::AppInfo::all()
        .into_iter()
        .filter(|info| info.should_show())
        .filter_map(|info| {
            Some(App {
                id: info.id()?.to_string(),
                name: info.display_name().to_string(),
                info,
            })
        })
        .collect();
    apps.sort_by_cached_key(|app| (app.name.to_lowercase(), app.id.clone()));
    apps.dedup_by(|later, kept| later.id == kept.id);
    apps
}

pub(super) fn app_icon(app: &impl IsA<gio::AppInfo>) -> gtk::Image {
    let image = match app.as_ref().icon() {
        Some(icon) => gtk::Image::from_gicon(&icon),
        None => crate::assets::primary_icon(icons::APP_WINDOW, 22),
    };
    image.set_pixel_size(crate::assets::fixed_icon_px(22));
    image
}
