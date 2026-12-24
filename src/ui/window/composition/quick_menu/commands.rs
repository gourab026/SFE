// SPDX-License-Identifier: MIT

//! Tools and window commands as quick menu rows.

use std::rc::Rc;

use gtk::prelude::*;

use super::Reading;
use crate::{
    app::{Browser, undo_steps},
    i18n::tr,
    ui::{
        browser::BrowserView,
        keys::{self, Command, bindings::*},
        preferences::PreferenceManager,
        projects,
        quick_menu::{Row, Section, flat_from_menu, from_menu},
        settings::command_name,
    },
};

/// Rows of the folder menu that are tools rather than edits.
const FOLDER_TOOLS: [&str; 4] = [
    "Disk Usage…",
    "Find Duplicates…",
    "Compare with the Other Half…",
    "Undo History…",
];

/// Folder rows an item's menu has as well, for the same folder.
const SHARED_ROWS: [&str; 3] = ["New Folder", "New File", "New from Template"];

const WINDOW_COMMANDS: [(Command, &str); 15] = [
    (TAB_NEW, "new-tab"),
    (TAB_CLOSE, "close-tab"),
    (TAB_REOPEN, "reopen-tab"),
    (TAB_NEXT, "next-tab"),
    (TAB_PREVIOUS, "previous-tab"),
    (SPLIT_VIEW, "split-view"),
    (SPLIT_DIRECTION, "split-direction"),
    (SPLIT_COPY, "split-copy"),
    (SPLIT_MOVE, "split-move"),
    (JUMP_TO_FOLDER, "jump-folder"),
    (PROJECT_GO, "go-to-project"),
    (PROJECT_NEW, "new-project"),
    (PROJECT_ADD, "add-to-project"),
    (PROJECT_SAVE_TABS, "save-tabs-as-project"),
    (PROJECT_OPEN, "open-current-project"),
];

fn with_keys(row: Row, command: Command) -> Row {
    row.keys(keys::label(&keys::Keys::One(command.shown())))
}

pub(super) fn sections(reading: &Rc<Reading>) -> Vec<Section> {
    let folder = from_menu(folder_menu(reading, false));
    [
        Section::untitled(tools(reading)),
        Section::new(tr("This folder"), folder),
        Section::new(tr("This window"), window_rows(reading)),
    ]
    .into_iter()
    .filter(|section| !section.rows.is_empty())
    .collect()
}

/// The folder menu's tools, or everything else in it.
fn folder_menu(reading: &Reading, tools: bool) -> Vec<crate::ui::quick_menu::MenuRow> {
    let names = FOLDER_TOOLS.map(tr);
    reading
        .actions
        .as_ref()
        .map(|actions| actions.folder_rows())
        .unwrap_or_default()
        .into_iter()
        .filter(|row| names.contains(&row.label) == tools)
        .collect()
}

/// The folder's own commands, for a search through everything.
pub(super) fn folder_rows(reading: &Reading) -> Vec<Row> {
    let mut rows = folder_menu(reading, false);
    if let Some((_, actions)) = reading.selection() {
        let listed: Vec<_> = actions
            .item_rows()
            .into_iter()
            .map(|row| row.label)
            .collect();
        let shared = SHARED_ROWS.map(tr);
        rows.retain(|row| !(shared.contains(&row.label) && listed.contains(&row.label)));
    }
    let name = reading
        .folder
        .as_ref()
        .map(|folder| folder.display_name())
        .unwrap_or_default();
    flat_from_menu(rows, &name)
}

pub(super) fn tools(reading: &Reading) -> Vec<Row> {
    let mut rows = from_menu(folder_menu(reading, true));
    if PreferenceManager::shared().free_up_space() {
        let view = reading.reach.view.clone();
        rows.push(Row::command(tr("Free up space…"), move || {
            if let Some(view) = view.upgrade() {
                view.free_up_space();
            }
        }));
    }
    let sidebar = reading.reach.sidebar.clone();
    rows.push(Row::command(tr("Connect to server…"), move || {
        if let Some(sidebar) = sidebar.upgrade() {
            sidebar.connect_to_server();
        }
    }));
    rows
}

pub(super) fn window_rows(reading: &Rc<Reading>) -> Vec<Row> {
    let mut rows = view_rows(reading);
    rows.extend(action_rows(reading));
    let toggle = reading.reach.sidebar_toggle.clone();
    rows.push(with_keys(
        Row::command(command_name(SIDEBAR), move || {
            if let Some(toggle) = toggle.upgrade() {
                toggle.emit_clicked();
            }
        }),
        SIDEBAR,
    ));
    let shortcuts = reading.reach.shortcuts.clone();
    rows.push(with_keys(
        Row::command(command_name(REFERENCE), move || {
            shortcuts.toggle_reference();
        }),
        REFERENCE,
    ));
    rows
}

type ViewCommand = fn(&BrowserView);

/// Commands that only have keys or a toolbar button.
fn view_rows(reading: &Reading) -> Vec<Row> {
    let Some(view) = reading.reach.view.upgrade() else {
        return Vec::new();
    };
    let browser = view.browser();
    let filterable = reading
        .folder
        .as_ref()
        .is_some_and(|folder| !folder.is_overview())
        && !PreferenceManager::shared().tenxer_mode();
    let commands: [(Command, bool, ViewCommand); 8] = [
        (HISTORY_BACK, browser.can_go_back(), |view| {
            view.browser().back();
        }),
        (HISTORY_FORWARD, browser.can_go_forward(), |view| {
            view.browser().forward();
        }),
        (PARENT_FOLDER, has_parent(&browser), |view| {
            view.browser().parent();
        }),
        (LOCATION, true, BrowserView::begin_location_edit),
        (DUPLICATE, reading.can_duplicate, |view| {
            view.duplicate_selection();
        }),
        (UNDO, can_replay(false), |view| {
            view.undo_last_operation();
        }),
        (REDO, can_replay(true), |view| {
            view.redo_last_operation();
        }),
        (FILTER, filterable, |view| {
            view.show_filter();
        }),
    ];
    commands
        .into_iter()
        .filter(|(_, offered, _)| *offered)
        .map(|(command, _, run)| {
            let view = view.downgrade();
            let row = Row::command(command_name(command), move || {
                if let Some(view) = view.upgrade() {
                    run(&view);
                }
            });
            with_keys(row, command)
        })
        .collect()
}

/// Whether there is a file change to undo or redo, as the undo history's buttons check.
fn can_replay(redo: bool) -> bool {
    let running = [false, true]
        .into_iter()
        .flat_map(undo_steps)
        .any(|step| step.running);
    !running && !undo_steps(redo).is_empty()
}

fn has_parent(browser: &Rc<Browser>) -> bool {
    browser
        .active_location()
        .is_some_and(|location| location.parent().is_some())
}

fn action_rows(reading: &Rc<Reading>) -> Vec<Row> {
    let selected = reading.selection().is_some();
    let has_projects = !projects::all().is_empty();
    WINDOW_COMMANDS
        .iter()
        .filter(|&&(command, name)| {
            let offered = if command == TAB_PREVIOUS {
                reading.reach.enabled("next-tab")
            } else if [SPLIT_COPY, SPLIT_MOVE].contains(&command) {
                selected
            } else if command == PROJECT_ADD {
                selected && has_projects
            } else {
                has_projects || ![PROJECT_GO, PROJECT_OPEN].contains(&command)
            };
            offered && reading.reach.enabled(name)
        })
        .map(|&(command, name)| {
            let label = if command == SPLIT_VIEW && reading.reach.enabled("split-copy") {
                tr("Close split view")
            } else {
                command_name(command)
            };
            let reach = reading.reach.clone();
            with_keys(
                Row::command(label, move || reach.activate(name, None)),
                command,
            )
        })
        .collect()
}
