// SPDX-License-Identifier: MIT

//! Reads an existing menu's rows, so the quick menu offers the same commands
//! with the same checks.

use std::rc::Rc;

use gtk::{gio, glib, prelude::*};

/// The action groups a menu's rows name, by prefix.
pub(in crate::ui) type Groups = Vec<(&'static str, gio::SimpleActionGroup)>;

#[derive(Clone)]
pub(in crate::ui) struct MenuRow {
    pub label: String,
    pub icon: Option<gio::Icon>,
    pub keys: String,
    /// Deletes or changes something for good.
    pub danger: bool,
    pub kind: MenuRowKind,
}

#[derive(Clone)]
pub(in crate::ui) enum MenuRowKind {
    Command(Rc<dyn Fn()>),
    /// A command that sets a state, and whether that state is set now.
    Choice(Rc<dyn Fn()>, bool),
    Submenu(Vec<MenuRow>),
}

fn attribute<T: glib::variant::FromVariant>(
    model: &gio::MenuModel,
    index: i32,
    name: &str,
) -> Option<T> {
    model.item_attribute_value(index, name, None)?.get()
}

/// The rows of `model` that can run now, with its sections joined.
pub(in crate::ui) fn runnable_rows(model: &gio::MenuModel, groups: &Groups) -> Vec<MenuRow> {
    let mut rows = Vec::new();
    for index in 0..model.n_items() {
        if let Some(section) = model.item_link(index, "section") {
            rows.extend(runnable_rows(&section, groups));
        } else if let Some(row) = runnable_row(model, index, groups) {
            rows.push(row);
        }
    }
    rows
}

fn runnable_row(model: &gio::MenuModel, index: i32, groups: &Groups) -> Option<MenuRow> {
    let label: String = attribute(model, index, "label")?;
    let kind = match model.item_link(index, "submenu") {
        Some(submenu) => {
            let rows = runnable_rows(&submenu, groups);
            if rows.is_empty() {
                return None;
            }
            MenuRowKind::Submenu(rows)
        }
        None => command(
            &attribute::<String>(model, index, "action")?,
            model.item_attribute_value(index, "target", None),
            groups,
        )?,
    };
    Some(MenuRow {
        label: label.replace("__", "_"),
        icon: model
            .item_attribute_value(index, "icon", None)
            .and_then(|icon| gio::Icon::deserialize(&icon)),
        keys: attribute(model, index, "x-strata-shortcut").unwrap_or_default(),
        danger: attribute(model, index, "x-strata-danger").unwrap_or(false),
        kind,
    })
}

fn command(action: &str, target: Option<glib::Variant>, groups: &Groups) -> Option<MenuRowKind> {
    let (prefix, name) = action.split_once('.')?;
    let (_, group) = groups.iter().find(|(known, _)| *known == prefix)?;
    if !group.has_action(name) || !group.is_action_enabled(name) {
        return None;
    }
    let set = group.action_state(name).map(|state| match &target {
        Some(target) => state == *target,
        None => state.get().unwrap_or(false),
    });
    let (group, name) = (group.clone(), name.to_owned());
    let run: Rc<dyn Fn()> = Rc::new(move || group.activate_action(&name, target.as_ref()));
    Some(match set {
        Some(set) => MenuRowKind::Choice(run, set),
        None => MenuRowKind::Command(run),
    })
}
