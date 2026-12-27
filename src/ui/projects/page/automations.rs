// SPDX-License-Identifier: MIT

//! The project's own actions, and the folder rules that tidy files into it.

use std::{
    path::Path,
    rc::{Rc, Weak},
};

use gtk::{gio, glib, prelude::*};

use super::{Page, hint, menu::Menu, on_click, remove_button, row, row_button, text_button};
use crate::{
    assets::icons,
    i18n::tr,
    services::{
        ActionHandle,
        habits::Habit,
        projects::{ActionLink, Project, Rule},
    },
    ui::{
        actions::{DEFAULT_ACTION_ICON, action_icon},
        controls::form_check_button,
        paged::{PagedList, ROWS},
        projects::{command_dialog, panel::Panel, rule_dialog, start, suggestion, tidy},
        settings::WrapRow,
    },
};

pub(super) fn append_actions(body: &gtk::Box, page: &Weak<Page>) -> Rc<PagedList> {
    let Panel {
        frame,
        body: content,
        ..
    } = Panel::new("Actions");
    body.append(&frame);
    let list = PagedList::new(ROWS, 4);
    list.append_to(&content);
    let buttons = WrapRow::new(8);
    let command = text_button("New command…");
    on_click(&command, page, |page, button| {
        command_dialog::show(button, &page.id);
    });
    let existing = text_button("Add an action…");
    on_click(&existing, page, show_action_menu);
    buttons.append(&command);
    buttons.append(&existing);
    content.append(&hint(&tr(
        "These show only inside this project. Make more in Settings → Actions.",
    )));
    content.append(&buttons);
    list
}

/// Lists the custom actions the project does not have yet.
fn show_action_menu(page: &Rc<Page>, button: &gtk::Button) {
    let Some(project) = page.project() else {
        return;
    };
    let menu = Menu::new(page);
    let catalog = page.catalog.borrow().clone();
    let free: Vec<&Rc<ActionHandle>> = catalog
        .actions()
        .iter()
        .filter(|action| project.actions.iter().all(|link| link.id != action.id()))
        .collect();
    if free.is_empty() {
        menu.append(&hint(&tr("No other actions yet")));
    }
    for action in free {
        let id = action.id().to_owned();
        menu.add(action.name(), move |page| {
            let id = id.clone();
            page.edit(move |project| project.actions.push(ActionLink { id, on_open: false }));
        });
    }
    menu.show(button);
}

pub(super) fn show_actions(page: &Rc<Page>, project: &Project) {
    let catalog = page.catalog.borrow().clone();
    let row = |link: &ActionLink| -> gtk::Widget {
        let action = catalog
            .actions()
            .iter()
            .find(|action| action.id() == link.id);
        action_row(page, link, action.map(Rc::as_ref)).upcast()
    };
    let rows: Vec<_> = project.actions.iter().map(row).collect();
    page.actions.show(&rows);
}

fn action_row(page: &Rc<Page>, link: &ActionLink, action: Option<&ActionHandle>) -> gtk::Box {
    let weak = Rc::downgrade(page);
    let row = row();
    let icon = action.map_or(DEFAULT_ACTION_ICON, |action| {
        action_icon(action.definition.icon.as_deref())
    });
    let usable = action.is_some_and(|action| action.definition.enabled);
    let detail = match action {
        Some(_) if usable => String::new(),
        _ => tr("This action was deleted or turned off"),
    };
    let name = action.map_or(link.id.as_str(), ActionHandle::name);
    let icon = crate::assets::primary_icon(icon, 18);
    let main = row_button(&icon, name, &detail);
    main.set_sensitive(usable);
    let id = link.id.clone();
    on_click(&main, &weak, move |page, _| {
        if let (Some(view), Some(project)) = (page.view(), page.project()) {
            start::run_action(&view, &project, &id);
        }
    });
    row.append(&main);
    row.append(&on_open_check(&weak, link));
    let remove = remove_button("Remove from project");
    let id = link.id.clone();
    on_click(&remove, &weak, move |page, _| {
        let id = id.clone();
        page.edit(move |project| project.actions.retain(|link| link.id != id));
    });
    row.append(&remove);
    row
}

fn on_open_check(page: &Weak<Page>, link: &ActionLink) -> gtk::CheckButton {
    let check = form_check_button(&tr("Runs when the project opens"));
    check.set_valign(gtk::Align::Center);
    check.set_active(link.on_open);
    let (page, id) = (page.clone(), link.id.clone());
    check.connect_toggled(move |check| {
        let Some(page) = page.upgrade() else {
            return;
        };
        let (on_open, id) = (check.is_active(), id.clone());
        page.edit_in_place(move |project| {
            for link in &mut project.actions {
                if link.id == id {
                    link.on_open = on_open;
                }
            }
        });
    });
    check
}

/// Reads the custom actions again, since Settings may have changed them.
pub(super) fn reload_actions(page: &Rc<Page>) {
    let loading = crate::ui::actions::shared().reload();
    let weak = Rc::downgrade(page);
    glib::spawn_future_local(async move {
        let catalog = loading.await;
        let Some(page) = weak.upgrade() else {
            return;
        };
        let names = |catalog: &crate::services::ActionCatalog| {
            catalog
                .actions()
                .iter()
                .map(|action| action.definition.clone())
                .collect::<Vec<_>>()
        };
        let before = page.catalog.replace(catalog.clone());
        if names(&before) != names(&catalog)
            && let Some(project) = page.project()
        {
            show_actions(&page, &project);
        }
    });
}

pub(super) fn append_rules(body: &gtk::Box, page: &Weak<Page>) -> Rc<PagedList> {
    let Panel {
        frame,
        body: content,
        ..
    } = Panel::new("Folder rules");
    body.append(&frame);
    let list = PagedList::new(ROWS, 4);
    list.append_to(&content);
    let buttons = WrapRow::new(8);
    let add = text_button("Add rule…");
    on_click(&add, page, |page, button| {
        rule_dialog::show(button, &page.id, None)
    });
    buttons.append(&add);
    content.append(&hint(&tr(
        "A rule finds files for this project, such as new PDFs in Downloads. Nothing moves until you say so.",
    )));
    content.append(&buttons);
    list
}

pub(super) fn show_rules(page: &Rc<Page>, project: &Project) {
    let rules = project.rules.iter().enumerate();
    let mut rows: Vec<gtk::Widget> = rules
        .map(|(index, rule)| rule_row(page, index, rule).upcast())
        .collect();
    for habit in crate::ui::habits::possible_rules() {
        if project.contains(&habit.to)
            && let Some(rule) = suggestion::rule_from(&habit)
        {
            rows.push(suggested_rule_row(page, habit, rule).upcast());
        }
    }
    page.rules.show(&rows);
}

/// A rule the user's own moves suggest. It becomes one only through the dialog.
fn suggested_rule_row(page: &Rc<Page>, habit: Habit, rule: Rule) -> gtk::Box {
    let weak = Rc::downgrade(page);
    let row = row();
    let icon = crate::assets::primary_icon(icons::FOLDER_INPUT, 18);
    let moves = crate::i18n::count("moves_by_hand", habit.moves as usize);
    let main = row_button(&icon, &rule_text(&rule), &moves);
    on_click(&main, &weak, move |page, button| {
        rule_dialog::show(button, &page.id, Some(&rule));
    });
    row.append(&main);
    let add = text_button("Add rule…");
    let clicked = main.downgrade();
    on_click(&add, &weak, move |_, _| {
        if let Some(main) = clicked.upgrade() {
            main.emit_clicked();
        }
    });
    row.append(&add);
    let dismiss = remove_button("Dismiss suggestion");
    on_click(&dismiss, &weak, move |page, _| {
        crate::ui::habits::decline(&habit);
        if let Some(project) = page.project() {
            show_rules(page, &project);
        }
    });
    row.append(&dismiss);
    row
}

fn rule_row(page: &Rc<Page>, index: usize, rule: &Rule) -> gtk::Box {
    let weak = Rc::downgrade(page);
    let row = row();
    let waiting = page.waiting.borrow().get(index).cloned();
    let status = match &waiting {
        None => String::new(),
        Some(None) => tr("The folder could not be read"),
        Some(Some(files)) if files.is_empty() => tr("Nothing waiting"),
        Some(Some(files)) => crate::i18n::count("files_waiting", files.len()),
    };
    let files = waiting.flatten().unwrap_or_default();
    let icon = crate::assets::primary_icon(icons::FOLDER_INPUT, 18);
    let main = row_button(&icon, &rule_text(rule), &status);
    main.set_sensitive(!files.is_empty());
    on_click(&main, &weak, move |page, _| review(page, index));
    row.append(&main);
    if !files.is_empty() {
        let review = text_button("Review…");
        let main = main.downgrade();
        on_click(&review, &weak, move |_, _| {
            if let Some(main) = main.upgrade() {
                main.emit_clicked();
            }
        });
        row.append(&review);
    }
    let remove = remove_button("Remove rule");
    let gone = rule.clone();
    on_click(&remove, &weak, move |page, _| {
        let gone = gone.clone();
        page.edit(move |project| project.rules.retain(|rule| *rule != gone));
    });
    row.append(&remove);
    row
}

/// Shows the files the rule at `index` would move.
fn review(page: &Page, index: usize) {
    let waiting = page.waiting.borrow().get(index).cloned().flatten();
    let rule = page
        .project()
        .and_then(|project| project.rules.get(index).cloned());
    if let (Some(view), Some(rule), Some(files)) = (page.view(), rule, waiting) {
        tidy::show(&view, &rule, &files);
    }
}

/// Shows the files of the first rule that found some.
pub(super) fn review_first(page: &Page) {
    let found = |files: &Option<Vec<_>>| files.as_ref().is_some_and(|files| !files.is_empty());
    let index = page.waiting.borrow().iter().position(found);
    if let Some(index) = index {
        review(page, index);
    }
}

/// One sentence for a rule, such as "PDF files in Downloads go to Invoices".
pub(in crate::ui::projects) fn rule_text(rule: &Rule) -> String {
    let name = |path: Option<std::path::PathBuf>| {
        path.as_deref().and_then(Path::file_name).map_or_else(
            || "/".to_owned(),
            |name| name.to_string_lossy().into_owned(),
        )
    };
    let types = crate::i18n::list(rule.extensions.iter().map(|kind| kind.to_uppercase()));
    let (from, to) = (name(rule.source()), name(rule.destination()));
    let text = rule.name_contains.as_str();
    match (rule.extensions.is_empty(), text.is_empty()) {
        (true, true) => rust_i18n::t!("All files in %{from} go to %{to}", from = from, to = to),
        (false, true) => rust_i18n::t!(
            "%{types} files in %{from} go to %{to}",
            types = types,
            from = from,
            to = to
        ),
        (true, false) => rust_i18n::t!(
            "Files named “%{text}” in %{from} go to %{to}",
            text = text,
            from = from,
            to = to
        ),
        (false, false) => rust_i18n::t!(
            "%{types} files named “%{text}” in %{from} go to %{to}",
            types = types,
            text = text,
            from = from,
            to = to
        ),
    }
    .into_owned()
}

/// Looks for waiting files off the interface thread.
pub(super) fn check_rules(page: &Rc<Page>) {
    let Some(rules) = page
        .project()
        .map(|project| project.rules)
        .filter(|rules| !rules.is_empty())
    else {
        return;
    };
    let weak = Rc::downgrade(page);
    let checked = rules.clone();
    glib::spawn_future_local(async move {
        let found = gio::spawn_blocking(move || {
            rules
                .iter()
                .map(|rule| rule.waiting().ok())
                .collect::<Vec<_>>()
        })
        .await;
        let (Ok(found), Some(page)) = (found, weak.upgrade()) else {
            return;
        };
        let Some(project) = page.project().filter(|project| project.rules == checked) else {
            return;
        };
        if *page.waiting.borrow() != found {
            page.waiting.replace(found);
            show_rules(&page, &project);
            super::worth::show(&page);
        }
    });
}
