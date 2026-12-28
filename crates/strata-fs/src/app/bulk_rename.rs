// SPDX-License-Identifier: MIT
//! New names for several items in one folder: find and replace in each name,
//! then optionally number them in order. Extensions are left alone.

use std::collections::HashSet;

use crate::services::validate_basename;

mod from_text;

pub use from_text::names_from_text;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct RenameRule {
    pub find: String,
    pub replace: String,
    pub number: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PlannedName {
    Unchanged,
    New(String),
    Invalid(&'static str),
    /// Another item in the batch or the folder already has this name.
    Taken(String),
}

impl PlannedName {
    pub fn blocks(&self) -> bool {
        matches!(self, Self::Invalid(_) | Self::Taken(_))
    }
}

/// Plans a name for each of `names`. `folder` holds every name in the folder,
/// including `names` themselves. A batch never reuses a name another item
/// still holds, so the renames are safe in any order.
pub fn plan(names: &[String], folder: &HashSet<String>, rule: &RenameRule) -> Vec<PlannedName> {
    plan_from(names, names, folder, rule)
}

/// Like [`plan`], but the rule starts from `bases`, one for each of `names`.
pub fn plan_from(
    names: &[String],
    bases: &[String],
    folder: &HashSet<String>,
    rule: &RenameRule,
) -> Vec<PlannedName> {
    let width = names.len().to_string().len();
    let wanted: Vec<String> = bases
        .iter()
        .enumerate()
        .map(|(index, name)| new_name(name, rule, index + 1, width))
        .collect();
    let mut counts = std::collections::HashMap::<&str, usize>::new();
    for (name, target) in names.iter().zip(&wanted) {
        if target != name {
            *counts.entry(target.as_str()).or_default() += 1;
        }
    }
    names
        .iter()
        .zip(&wanted)
        .map(|(name, target)| {
            if target == name {
                PlannedName::Unchanged
            } else if let Err(message) = validate_basename(target) {
                PlannedName::Invalid(message)
            } else if counts.get(target.as_str()).copied().unwrap_or(0) > 1
                || folder.contains(target)
            {
                PlannedName::Taken(target.clone())
            } else {
                PlannedName::New(target.clone())
            }
        })
        .collect()
}

/// The names to show where at most `limit` fit, those that block the batch first.
pub fn shown(planned: &[PlannedName], limit: usize) -> Vec<usize> {
    let mut order: Vec<usize> = (0..planned.len()).collect();
    if order.len() > limit {
        order.sort_by_key(|index| !planned[*index].blocks());
        order.truncate(limit);
    }
    order
}

fn new_name(name: &str, rule: &RenameRule, position: usize, width: usize) -> String {
    let (stem, extension) = split_extension(name);
    let mut stem = if rule.find.is_empty() {
        stem.to_owned()
    } else {
        stem.replace(&rule.find, &rule.replace)
    };
    if rule.number {
        stem = format!("{stem} {position:0width$}");
    }
    format!("{stem}{extension}")
}

/// Only the last extension counts, and a leading dot belongs to the name.
fn split_extension(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (name, ""),
    }
}

#[cfg(test)]
mod tests;
