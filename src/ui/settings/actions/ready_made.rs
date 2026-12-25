// SPDX-License-Identifier: MIT

//! Bundled recipes that become custom actions with one click.

use std::{cell::RefCell, rc::Rc};

use gtk::{glib, prelude::*};

use super::{ActionExample, append_heading, draft_definition, editor::default_entrypoint, search};
use crate::{
    assets::{self, icons},
    i18n::tr,
    model::{InputKind, action::examples::ready_made_actions},
    services::{ActionRegistry, ActionScript, ActionWriteRequest},
    ui::{accessibility, actions::action_icon, modal::show_error_dialog, settings::settings_group},
};

pub(super) fn append(content: &gtk::Box, registry: &Rc<ActionRegistry>) {
    append_heading(content, "READY-MADE ACTIONS");
    let note = gtk::Label::new(Some(&tr(
        "Add one with a click. You can change its script, name and rules afterwards.",
    )));
    note.set_xalign(0.0);
    note.set_wrap(true);
    note.add_css_class("settings-section-description");
    content.append(&note);
    let group = settings_group(content, "");
    search::tag(&group, "Ready-made actions");
    let offers: Vec<_> = ready_made_actions()
        .iter()
        .map(|example| {
            let offer = Offer::new(example, registry);
            group.append(&offer.row);
            offer
        })
        .collect();
    let update = {
        let registry = Rc::downgrade(registry);
        move || {
            if let Some(registry) = registry.upgrade() {
                let catalog = registry.catalog();
                for offer in &offers {
                    offer.show_added(catalog.get(offer.id).is_some());
                }
            }
        }
    };
    update();
    let observer = RefCell::new(Some(registry.observe(Rc::new(update))));
    group.connect_destroy(move |_| {
        observer.borrow_mut().take();
    });
}

struct Offer {
    id: &'static str,
    row: gtk::Box,
    add: gtk::Button,
    added: gtk::Box,
}

impl Offer {
    fn new(example: &'static ActionExample, registry: &Rc<ActionRegistry>) -> Self {
        let name = tr(example.name);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        row.add_css_class("settings-option");
        let icon = assets::text_icon(action_icon(Some(example.icon)), assets::NAV_ICON_PX);
        icon.set_valign(gtk::Align::Start);
        row.append(&icon);
        row.append(&copy(example, &name));
        let add = gtk::Button::with_label(&tr("Add"));
        add.add_css_class("settings-action-button");
        add.set_valign(gtk::Align::Center);
        accessibility::set_label(&add, &rust_i18n::t!("Add %{name}", name = name));
        let registry = registry.clone();
        add.connect_clicked(move |button| add_to(&registry, example, button));
        row.append(&add);
        let added = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        added.add_css_class("integration-installed");
        added.append(&assets::primary_icon(icons::CHECK, assets::STATUS_ICON_PX));
        let state = gtk::Label::new(Some(&tr("Added")));
        state.add_css_class("settings-control-label");
        added.append(&state);
        row.append(&added);
        Self {
            id: example.id,
            row,
            add,
            added,
        }
    }

    fn show_added(&self, is_added: bool) {
        self.add.set_visible(!is_added);
        self.added.set_visible(is_added);
    }
}

fn copy(example: &ActionExample, name: &str) -> gtk::Box {
    let copy = gtk::Box::new(gtk::Orientation::Vertical, 2);
    copy.set_hexpand(true);
    copy.set_valign(gtk::Align::Center);
    let description = tr(example.description);
    let requirements = rust_i18n::t!("Requires: %{value1}", value1 = tr(example.requirements));
    for (text, class) in [
        (name, "settings-option-title"),
        (description.as_str(), "settings-option-description"),
        (requirements.as_ref(), "settings-option-description"),
    ] {
        let label = gtk::Label::new(Some(text));
        label.set_xalign(0.0);
        label.set_wrap(true);
        label.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        label.add_css_class(class);
        copy.append(&label);
    }
    copy
}

fn add_to(registry: &Rc<ActionRegistry>, example: &ActionExample, button: &gtk::Button) {
    button.set_sensitive(false);
    let created = registry.create(request(example));
    let button = button.clone();
    glib::spawn_future_local(async move {
        let created = created.await;
        button.set_sensitive(true);
        if let Err(error) = created {
            show_error_dialog(
                &button,
                &tr("Unable to save the action"),
                &error.user_message(),
            );
        }
    });
}

/// The recipe as an enabled action. One that changes the originals asks before it runs.
pub(super) fn request(example: &ActionExample) -> ActionWriteRequest {
    let runtime = example.runtime();
    let mut definition = draft_definition(runtime, example.mode);
    definition.id = example.id.to_owned();
    definition.name = tr(example.name);
    definition.description = Some(tr(example.description));
    definition.icon = Some(example.icon.to_owned());
    definition.when.kinds = if example.folders {
        vec![InputKind::File, InputKind::Folder]
    } else {
        vec![InputKind::File]
    };
    definition.when.extensions = example
        .extensions
        .iter()
        .map(|extension| (*extension).to_owned())
        .collect();
    definition.when.min_items = example.min_items;
    definition.run.confirm = example.changes_originals;
    ActionWriteRequest {
        definition,
        script: Some(ActionScript {
            file_name: default_entrypoint(runtime).to_owned(),
            contents: example.script(),
        }),
    }
}
