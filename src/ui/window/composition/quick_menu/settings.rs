// SPDX-License-Identifier: MIT

//! Settings, the view and the sort order as quick menu rows.

use std::rc::Rc;

use gtk::prelude::*;

use super::{Reach, Reading};
use crate::{
    i18n::tr,
    ui::{
        browser::{WeakBrowserView, sort_rows},
        browser_modes::BrowserMode,
        keys::{self, bindings::SETTINGS},
        preferences::PreferenceManager,
        quick_menu::{Level, Row, RowRun, Section, from_menu},
        settings::{Control, Setting, quick_settings},
        window::apply_browser_mode,
    },
};

const MODES: [(&str, BrowserMode); 3] = [
    ("Columns", BrowserMode::Columns),
    ("Icons", BrowserMode::Icons),
    ("List", BrowserMode::List),
];

pub(super) fn sections(reading: &Rc<Reading>) -> Vec<Section> {
    let reach = &reading.reach;
    let mut sections = vec![Section::new(tr("VIEW"), view_rows(reach))];
    sections.extend(quick_settings().into_iter().map(|(page, settings)| {
        let rows = settings
            .into_iter()
            .map(|setting| setting_row(reach, setting))
            .collect();
        Section::new(page, rows)
    }));
    sections.push(Section::untitled(vec![window_row(reach)]));
    sections
}

/// The same rows in one list; each says which page it is on.
pub(super) fn searchable(reading: &Rc<Reading>) -> Vec<Row> {
    let reach = &reading.reach;
    let mut rows = view_rows(reach);
    for (page, settings) in quick_settings() {
        rows.extend(
            settings
                .into_iter()
                .map(|setting| setting_row(reach, setting).detail(&page)),
        );
    }
    rows.push(window_row(reach));
    rows
}

fn window_row(reach: &Rc<Reach>) -> Row {
    let reach = reach.clone();
    Row::command(tr("Open the Settings window"), move || {
        reach.activate("settings-at", Some(&"".to_variant()));
    })
    .keys(keys::label(&keys::Keys::One(SETTINGS.shown())))
}

fn setting_row(reach: &Rc<Reach>, setting: Setting) -> Row {
    let Setting {
        id,
        title,
        words,
        control,
    } = setting;
    let row = match control {
        Control::Switch { on, flip } => Row {
            value: Some(tr(if on { "On" } else { "Off" })),
            ..Row::new(title, RowRun::Change(flip))
        },
        Control::Choice { value, values } => {
            let level = Level::new(&title, tr("Find a value"), move || {
                let rows = values()
                    .into_iter()
                    .map(|value| Row {
                        ticked: Some(value.current),
                        ..Row::new(value.label, RowRun::Change(value.choose))
                    })
                    .collect();
                vec![Section::untitled(rows)]
            });
            Row {
                value: Some(value),
                ..Row::new(title, RowRun::Open(level))
            }
        }
        Control::InSettings => {
            let reach = reach.clone();
            Row::command(title, move || {
                reach.activate("settings-at", Some(&id.to_variant()));
            })
        }
    };
    row.aliases(words)
}

fn view_rows(reach: &Reach) -> Vec<Row> {
    let Some(view) = reach.view.upgrade() else {
        return Vec::new();
    };
    let current = MODES
        .iter()
        .find(|(_, mode)| *mode == view.view_mode())
        .map(|(name, _)| tr(name));
    let weak = view.downgrade();
    let modes = Level::new(tr("VIEW"), tr("Find a view"), move || {
        vec![Section::untitled(mode_rows(&weak))]
    });
    let weak = view.downgrade();
    let sorting = Level::new(tr("SORT BY"), tr("Find a sort order"), move || {
        vec![Section::untitled(sorting_rows(&weak))]
    });
    vec![
        Row {
            value: current,
            ..Row::new(tr("VIEW"), RowRun::Open(modes))
        },
        Row::new(tr("SORT BY"), RowRun::Open(sorting)),
    ]
}

fn mode_rows(view: &WeakBrowserView) -> Vec<Row> {
    let current = view.upgrade().map(|view| view.view_mode());
    MODES
        .iter()
        .map(|&(name, mode)| {
            let view = view.clone();
            let choose = move || {
                if let Some(view) = view.upgrade() {
                    apply_browser_mode(&view, &PreferenceManager::shared(), mode);
                }
            };
            Row {
                ticked: Some(current == Some(mode)),
                ..Row::new(tr(name), RowRun::Change(Rc::new(choose)))
            }
        })
        .collect()
}

fn sorting_rows(view: &WeakBrowserView) -> Vec<Row> {
    let Some(view) = view.upgrade() else {
        return Vec::new();
    };
    let browser = view.browser();
    browser
        .active_depth()
        .map(|depth| from_menu(sort_rows(&browser, depth)))
        .unwrap_or_default()
}
