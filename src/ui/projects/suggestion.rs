// SPDX-License-Identifier: MIT

//! Turns a move the user keeps making by hand into a folder rule, if they want.

use std::path::Path;

use gtk::prelude::*;

use super::{Purpose, all, choose, page::rule_text, rule_dialog};
use crate::{
    i18n::tr,
    model::Location,
    services::{
        habits::Habit,
        projects::{Item, Rule, target_for},
    },
    ui::browser::BrowserView,
};

pub(super) fn rule_from(habit: &Habit) -> Option<Rule> {
    let target = |path: &Path| target_for(&Location::local(path));
    Some(Rule {
        from: target(&habit.from)?,
        to: target(&habit.to)?,
        extensions: vec![habit.extension.clone()],
        name_contains: String::new(),
    })
}

/// Whether some project already moves these files there.
pub(crate) fn has_rule_for(habit: &Habit) -> bool {
    all().iter().flat_map(|project| &project.rules).any(|rule| {
        rule.source().as_deref() == Some(&habit.from)
            && rule.destination().as_deref() == Some(&habit.to)
            && (rule.extensions.is_empty() || rule.extensions.contains(&habit.extension))
    })
}

/// Offers a rule in the corner of the window, once per habit.
pub(crate) fn offer_rule(view: &BrowserView, habit: Habit) {
    let Some(rule) = rule_from(&habit) else {
        return;
    };
    let text = rust_i18n::t!(
        "You often do this by hand: %{rule}",
        rule = rule_text(&rule)
    );
    let weak = view.downgrade();
    crate::ui::notice::show_offer(&view.overlay(), &text, &tr("Add rule…"), move || {
        if let Some(view) = weak.upgrade() {
            add_to_a_project(&view, &habit, &rule);
        }
    });
}

/// A rule lives in a project: the one the folder is in, one the user picks, or a new
/// one, whose page then lists the suggestion.
fn add_to_a_project(view: &BrowserView, habit: &Habit, rule: &Rule) {
    let projects = all();
    let overlay = view.overlay();
    if let Some(project) = projects.iter().find(|project| project.contains(&habit.to)) {
        rule_dialog::show(&overlay, &project.id, Some(rule));
    } else if projects.is_empty() {
        let folder = Item::for_location(&Location::local(&habit.to), true);
        super::show_new(view, super::Start::Empty, folder.into_iter().collect());
    } else {
        let purpose = Purpose {
            title: "Add the rule to a project",
            confirm: "Choose",
        };
        let (anchor, rule) = (overlay.downgrade(), rule.clone());
        choose(&overlay, &purpose, move |project| {
            if let Some(anchor) = anchor.upgrade() {
                rule_dialog::show(&anchor, &project.id, Some(&rule));
            }
        });
    }
}
