// SPDX-License-Identifier: MIT

//! The four cards above the table. Two of them also filter it.

use gtk::prelude::*;

use super::{
    super::{meter, widgets},
    rows::{Filter, folders},
};
use crate::{
    i18n::{self, tr},
    services::sentrint::{Finding, Grade, Problems, Report, Severity},
    ui::accessibility,
};

/// The rest is still in the filter's list.
const FOLDERS_SHOWN: usize = 5;
const CARD_WIDTH: i32 = 230;

/// A bar that shows only its part of the problems while it is pressed.
pub(super) struct Bar {
    pub(super) button: gtk::ToggleButton,
    pub(super) of: BarOf,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum BarOf {
    Severity(Severity),
    Folder(String),
}

impl BarOf {
    pub(super) fn is_chosen(&self, filter: &Filter) -> bool {
        match self {
            Self::Severity(severity) => filter.severity == Some(*severity),
            Self::Folder(folder) => filter.folder.as_ref() == Some(folder),
        }
    }

    pub(super) fn choose(&self, filter: &mut Filter, chosen: bool) {
        match self {
            Self::Severity(severity) => filter.severity = chosen.then_some(*severity),
            Self::Folder(folder) => filter.folder = chosen.then(|| folder.clone()),
        }
    }
}

pub(super) fn card(title: &str) -> gtk::Box {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 10);
    card.add_css_class("security-card");
    card.set_hexpand(true);
    card.set_size_request(CARD_WIDTH, -1);
    card.append(&widgets::text(&tr(title), "security-term"));
    card
}

pub(super) fn grade(report: &Report) -> gtk::Box {
    let card = card("Grade");
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.append(&widgets::text(letter(report.grade), "security-grade"));
    let words = gtk::Box::new(gtk::Orientation::Vertical, 6);
    words.set_hexpand(true);
    words.set_valign(gtk::Align::Center);
    words.append(&widgets::text(&tr(band(report.grade)), "security-title"));
    words.append(&meter::meter(&[
        ("scan-accent", report.score.min(100)),
        ("security-track", 100_u32.saturating_sub(report.score)),
    ]));
    row.append(&words);
    card.append(&row);
    card.append(&widgets::text(&score(report.score), "security-detail"));
    card
}

fn letter(grade: Grade) -> &'static str {
    match grade {
        Grade::A => "A",
        Grade::B => "B",
        Grade::C => "C",
        Grade::D => "D",
        Grade::F => "F",
        Grade::Unknown => "–",
    }
}

fn band(grade: Grade) -> &'static str {
    match grade {
        Grade::A => "Secure",
        Grade::B => "Low risk",
        Grade::C => "Moderate risk",
        Grade::D => "High risk",
        Grade::F => "Critical risk",
        Grade::Unknown => "Unknown",
    }
}

fn score(score: u32) -> String {
    let next = [(25, "D"), (50, "C"), (70, "B"), (90, "A")]
        .into_iter()
        .find(|(start, _)| score < *start);
    match next {
        Some((start, grade)) => rust_i18n::t!(
            "%{score} of 100. %{grade} starts at %{start}.",
            score = score,
            grade = grade,
            start = start
        ),
        None => rust_i18n::t!("%{score} of 100", score = score),
    }
    .into_owned()
}

pub(super) fn severities(report: &Report) -> (gtk::Box, Vec<Bar>) {
    let card = card("By severity");
    let counts = Problems::from(report).by_severity();
    let most = counts.iter().map(|(_, count)| *count).max().unwrap_or(0);
    let bars = counts.map(|(severity, count)| {
        let content = widgets::severity_bar(severity, count, most);
        bar(
            &content,
            &widgets::severity_name(severity),
            count,
            BarOf::Severity(severity),
        )
    });
    (with_bars(card, &bars), bars.into())
}

pub(super) fn by_folder(findings: &[Finding]) -> (gtk::Box, Vec<Bar>) {
    let card = card("By folder");
    let folders = folders(findings);
    let most = folders.first().map_or(0, |(_, count)| *count);
    let bars: Vec<Bar> = folders
        .into_iter()
        .take(FOLDERS_SHOWN)
        .map(|(folder, count)| {
            let name = folder_name(&folder);
            let content = widgets::labelled_bar(&name, "scan-accent", (count, most));
            bar(&content, &name, count, BarOf::Folder(folder))
        })
        .collect();
    (with_bars(card, &bars), bars)
}

pub(super) fn folder_name(folder: &str) -> String {
    if folder.is_empty() {
        tr("Top folder")
    } else {
        folder.to_owned()
    }
}

fn with_bars(card: gtk::Box, bars: &[Bar]) -> gtk::Box {
    let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
    for bar in bars {
        list.append(&bar.button);
    }
    card.append(&list);
    card
}

fn bar(content: &gtk::Box, name: &str, count: u32, of: BarOf) -> Bar {
    let button = gtk::ToggleButton::builder()
        .child(content)
        .has_frame(false)
        .build();
    button.add_css_class("security-bar");
    let label = rust_i18n::t!(
        "%{label}: %{value}",
        label = name,
        value = i18n::count_u64("security_problems", count.into())
    );
    accessibility::set_label(&button, &label);
    accessibility::set_description(&button, Some(&tr("Show only these")));
    Bar { button, of }
}

#[cfg(test)]
mod tests;
