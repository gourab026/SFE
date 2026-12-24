// SPDX-License-Identifier: MIT

//! The rows of the quick menu and which of them a typed text shows.

use std::rc::Rc;

use gtk::gio;

use super::menu_rows::{MenuRow, MenuRowKind};
use crate::ui::settings::score_label;

/// Rows each kind of result may take while everything is searched.
pub(super) const RESULTS_PER_KIND: usize = 5;

#[derive(Clone, Default)]
pub(in crate::ui) enum RowIcon {
    #[default]
    None,
    /// One of `assets::icons`.
    Named(&'static str),
    Tinted(&'static str, String),
    Given(gio::Icon),
}

#[derive(Clone)]
pub(in crate::ui) enum RowRun {
    /// Closes the panel, then runs.
    Command(Rc<dyn Fn()>),
    /// Runs while the panel stays open, as a switch does.
    Change(Rc<dyn Fn()>),
    Open(Level),
}

#[derive(Clone)]
pub(in crate::ui) struct Row {
    pub label: String,
    /// Dim text after the label: where a folder is, or what a command acts on.
    pub detail: String,
    /// Words that find the row besides its label.
    pub aliases: String,
    pub icon: RowIcon,
    pub keys: String,
    pub value: Option<String>,
    /// Whether this value is the current one, for the values of a choice.
    pub ticked: Option<bool>,
    pub danger: bool,
    pub run: RowRun,
}

impl Row {
    pub(in crate::ui) fn new(label: impl Into<String>, run: RowRun) -> Self {
        Self {
            label: label.into(),
            detail: String::new(),
            aliases: String::new(),
            icon: RowIcon::None,
            keys: String::new(),
            value: None,
            ticked: None,
            danger: false,
            run,
        }
    }

    pub(in crate::ui) fn command(label: impl Into<String>, run: impl Fn() + 'static) -> Self {
        Self::new(label, RowRun::Command(Rc::new(run)))
    }

    pub(in crate::ui) fn icon(self, icon: RowIcon) -> Self {
        Self { icon, ..self }
    }

    pub(in crate::ui) fn detail(self, detail: impl Into<String>) -> Self {
        Self {
            detail: detail.into(),
            ..self
        }
    }

    pub(in crate::ui) fn aliases(self, aliases: impl Into<String>) -> Self {
        Self {
            aliases: aliases.into(),
            ..self
        }
    }

    pub(in crate::ui) fn keys(self, keys: impl Into<String>) -> Self {
        Self {
            keys: keys.into(),
            ..self
        }
    }

    fn score(&self, query: &str) -> Option<i32> {
        score_label(query, &self.label, &self.aliases)
    }
}

/// Rows under one heading.
#[derive(Clone, Default)]
pub(in crate::ui) struct Section {
    pub heading: Option<String>,
    pub rows: Vec<Row>,
}

impl Section {
    pub(in crate::ui) fn new(heading: impl Into<String>, rows: Vec<Row>) -> Self {
        Self {
            heading: Some(heading.into()),
            rows,
        }
    }

    pub(in crate::ui) fn untitled(rows: Vec<Row>) -> Self {
        Self {
            heading: None,
            rows,
        }
    }
}

pub(in crate::ui) type Sections = Rc<dyn Fn() -> Vec<Section>>;

/// One list the panel can show; its rows are read again whenever they may have changed.
#[derive(Clone)]
pub(in crate::ui) struct Level {
    pub title: String,
    pub prompt: String,
    /// Places keep their icons; rows that are only text have none inside a level.
    pub icons: bool,
    pub sections: Sections,
}

impl Level {
    pub(in crate::ui) fn new(
        title: impl Into<String>,
        prompt: impl Into<String>,
        sections: impl Fn() -> Vec<Section> + 'static,
    ) -> Self {
        Self {
            title: title.into(),
            prompt: prompt.into(),
            icons: false,
            sections: Rc::new(sections),
        }
    }

    pub(in crate::ui) fn with_icons(self) -> Self {
        Self {
            icons: true,
            ..self
        }
    }
}

/// The rows of each section that `query` finds, best first.
pub(super) fn matching(
    sections: impl IntoIterator<Item = Section>,
    query: &str,
    limit: usize,
) -> Vec<Section> {
    sections
        .into_iter()
        .filter_map(|section| {
            let mut found: Vec<_> = section
                .rows
                .into_iter()
                .filter_map(|row| Some((row.score(query)?, row)))
                .collect();
            // Stable, so rows that match equally well keep their own order.
            found.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
            found.truncate(limit);
            (!found.is_empty()).then(|| Section {
                heading: section.heading,
                rows: found.into_iter().map(|(_, row)| row).collect(),
            })
        })
        .collect()
}

/// The byte ranges of `label` that `query`'s words were found in.
pub(super) fn matched_ranges(label: &str, query: &str) -> Vec<(usize, usize)> {
    let mut ranges: Vec<(usize, usize)> = query
        .split_whitespace()
        .filter_map(|word| found_word(label, &word.to_lowercase()))
        .collect();
    ranges.sort_unstable();
    ranges.dedup_by(|next, kept| {
        let overlaps = next.0 <= kept.1;
        if overlaps {
            kept.1 = kept.1.max(next.1);
        }
        overlaps
    });
    ranges
}

/// The start of a word counts before letters inside one, as it does for the order.
fn found_word(label: &str, word: &str) -> Option<(usize, usize)> {
    let mut inside = None;
    let mut previous = None;
    for (start, character) in label.char_indices() {
        if let Some(end) = lowercase_prefix(&label[start..], word) {
            let range = (start, start + end);
            if previous.is_none_or(|previous: char| !previous.is_alphanumeric()) {
                return Some(range);
            }
            inside.get_or_insert(range);
        }
        previous = Some(character);
    }
    inside
}

/// How many bytes of `text` spell `word`, ignoring case.
fn lowercase_prefix(text: &str, word: &str) -> Option<usize> {
    let mut wanted = word.chars().peekable();
    for (index, character) in text.char_indices() {
        if wanted.peek().is_none() {
            return Some(index);
        }
        if !character
            .to_lowercase()
            .all(|lower| wanted.next() == Some(lower))
        {
            return None;
        }
    }
    wanted.peek().is_none().then_some(text.len())
}

fn menu_icon(icon: Option<gio::Icon>) -> RowIcon {
    icon.map_or(RowIcon::None, RowIcon::Given)
}

/// Turns a menu's rows into quick menu rows; submenus become levels.
pub(in crate::ui) fn from_menu(rows: Vec<MenuRow>) -> Vec<Row> {
    rows.into_iter()
        .map(|row| {
            let (run, ticked) = match row.kind {
                MenuRowKind::Command(run) => (RowRun::Command(run), None),
                MenuRowKind::Choice(run, set) => (RowRun::Change(run), Some(set)),
                MenuRowKind::Submenu(inner) => {
                    let sections = move || vec![Section::untitled(from_menu(inner.clone()))];
                    let level = Level::new(&row.label, crate::i18n::tr("Find an action"), sections);
                    (RowRun::Open(level), None)
                }
            };
            Row {
                icon: menu_icon(row.icon),
                keys: row.keys,
                danger: row.danger,
                ticked,
                ..Row::new(row.label, run)
            }
        })
        .collect()
}

/// Every command of a menu in one list. A row says which submenu it is from, or
/// else what the menu is about; the submenu's name finds its rows too.
pub(in crate::ui) fn flat_from_menu(rows: Vec<MenuRow>, about: &str) -> Vec<Row> {
    let mut flat = Vec::new();
    for row in rows {
        match row.kind {
            MenuRowKind::Submenu(inner) => flat.extend(
                flat_from_menu(inner, &row.label)
                    .into_iter()
                    .map(|inner| Row {
                        aliases: format!("{} {}", inner.aliases, row.label),
                        ..inner
                    }),
            ),
            _ => flat.extend(
                from_menu(vec![row])
                    .into_iter()
                    .map(|row| row.detail(about)),
            ),
        }
    }
    flat
}
