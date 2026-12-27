// SPDX-License-Identifier: MIT

//! Names picked by a pattern such as `*.pdf, IMG_??.jpg`.

use crate::services::fold_for_search;

#[cfg(test)]
mod tests;

/// Only `*` and `?` are special: brackets are common in file names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamePattern(Vec<Vec<char>>);

impl NamePattern {
    /// Commas and semicolons separate patterns. One without a wildcard matches anywhere in a name.
    pub fn parse(text: &str) -> Option<Self> {
        let patterns: Vec<Vec<char>> = text
            .split([',', ';'])
            .map(str::trim)
            .filter(|pattern| !pattern.is_empty())
            .map(|pattern| {
                let pattern = fold_for_search(pattern);
                if pattern.contains(['*', '?']) {
                    pattern.chars().collect()
                } else {
                    format!("*{pattern}*").chars().collect()
                }
            })
            .collect();
        (!patterns.is_empty()).then_some(Self(patterns))
    }

    pub fn matches(&self, name: &str) -> bool {
        let name: Vec<char> = fold_for_search(name).chars().collect();
        self.0.iter().any(|pattern| matches_whole(pattern, &name))
    }
}

fn matches_whole(pattern: &[char], name: &[char]) -> bool {
    let (mut at, mut read) = (0, 0);
    // The last `*`, and how much of the name it has taken so far.
    let mut star: Option<(usize, usize)> = None;
    while read < name.len() {
        match pattern.get(at) {
            Some('*') => {
                star = Some((at, read));
                at += 1;
            }
            Some(expected) if *expected == '?' || *expected == name[read] => {
                at += 1;
                read += 1;
            }
            _ => {
                let Some((star_at, taken)) = star else {
                    return false;
                };
                star = Some((star_at, taken + 1));
                at = star_at + 1;
                read = taken + 1;
            }
        }
    }
    pattern[at..].iter().all(|rest| *rest == '*')
}
