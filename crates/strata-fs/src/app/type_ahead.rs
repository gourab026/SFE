// SPDX-License-Identifier: MIT

//! Type to jump: which entry the letters typed so far lead to.

use std::time::{Duration, Instant};

use crate::services::fold_for_search;

/// A longer pause starts a new name.
const PAUSE: Duration = Duration::from_secs(1);

#[derive(Default)]
pub struct TypeAhead {
    typed: String,
    last: Option<Instant>,
}

impl TypeAhead {
    pub fn is_typing(&self, now: Instant) -> bool {
        !self.typed.is_empty()
            && self
                .last
                .is_some_and(|last| now.saturating_duration_since(last) < PAUSE)
    }

    /// Adds a character and returns everything typed for this name.
    pub fn push(&mut self, character: char, now: Instant) -> &str {
        if !self.is_typing(now) {
            self.typed.clear();
        }
        self.typed.push(character);
        self.last = Some(now);
        &self.typed
    }

    pub fn clear(&mut self) {
        self.typed.clear();
        self.last = None;
    }
}

/// The index of the name `typed` leads to, searching on from `current` and around.
/// The first letter leaves the current name; later letters may keep it. A repeated
/// letter that no name starts with walks the names with that letter.
pub fn jump_target<'a>(
    typed: &str,
    names: impl ExactSizeIterator<Item = &'a str> + Clone,
    current: Option<usize>,
) -> Option<usize> {
    let typed = fold_for_search(typed);
    let first = typed.chars().next()?;
    let single = typed.chars().nth(1).is_none();
    search(&typed, names.clone(), current, single).or_else(|| {
        let repeated = !single && typed.chars().all(|character| character == first);
        repeated
            .then(|| search(&first.to_string(), names, current, true))
            .flatten()
    })
}

fn search<'a>(
    prefix: &str,
    names: impl ExactSizeIterator<Item = &'a str> + Clone,
    current: Option<usize>,
    leave_current: bool,
) -> Option<usize> {
    let from = current.map_or(0, |current| current + usize::from(leave_current));
    let matches = |(_, name): &(usize, &str)| starts_with(name, prefix);
    names
        .clone()
        .enumerate()
        .skip(from)
        .find(matches)
        .or_else(|| names.enumerate().take(from).find(matches))
        .map(|(index, _)| index)
}

fn starts_with(name: &str, folded_prefix: &str) -> bool {
    match (name.bytes().next(), folded_prefix.bytes().next()) {
        (Some(name), Some(prefix)) if name.is_ascii() && prefix.is_ascii() => {
            if name.to_ascii_lowercase() != prefix {
                return false;
            }
        }
        (Some(_), Some(_)) => {}
        _ => return false,
    }
    fold_for_search(name).starts_with(folded_prefix)
}

#[cfg(test)]
mod tests;
