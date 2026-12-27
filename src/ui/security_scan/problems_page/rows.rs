// SPDX-License-Identifier: MIT

//! What a scan found, arranged for the table. All text here comes from the service.

use super::wording::Package;
use crate::services::{
    fold_for_search,
    sentrint::{Category, Finding, Id, Severity},
};

/// The same problem, in one place or in several.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Problem {
    /// The first of its findings.
    pub(super) id: Id,
    rule: String,
    message: String,
    pub(super) severity: Severity,
    pub(super) category: Category,
    pub(super) places: Vec<Place>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Place {
    /// Unchecked: it can be absolute or lead out of the repository.
    pub(super) file: String,
    pub(super) line: Option<u32>,
}

impl Problem {
    /// The dependency the problem is in, if it is in one.
    pub(super) fn package(&self) -> Option<Package<'_>> {
        Package::read(&self.message)
    }

    /// The service names no title, so the package or the first sentence is it.
    pub(super) fn title(&self) -> &str {
        self.package()
            .map_or_else(|| self.sentences().0, |package| package.name)
    }

    /// Empty for a package: its message only lists what [`Self::package`] tells.
    pub(super) fn explanation(&self) -> &str {
        match self.package() {
            Some(_) => "",
            None => self.sentences().1,
        }
    }

    fn sentences(&self) -> (&str, &str) {
        let message = self.message.trim();
        let end = message
            .char_indices()
            .find(|&(at, character)| {
                let rest = &message[at + character.len_utf8()..];
                character == '\n' || (character == '.' && rest.starts_with(char::is_whitespace))
            })
            .map_or(message.len(), |(at, _)| at);
        let title = message[..end].trim_end_matches('.');
        (title, message[end..].trim_start_matches('.').trim())
    }
}

/// From the worst to the least, one entry for each problem.
pub(super) fn problems(findings: &[Finding]) -> Vec<Problem> {
    let mut problems: Vec<Problem> = Vec::new();
    for finding in findings {
        let place = Place {
            file: finding.file_path.clone(),
            line: finding.line,
        };
        let known = problems.iter_mut().find(|problem| {
            problem.rule == finding.rule_id
                && problem.message == finding.message
                && problem.severity == finding.severity
                && problem.category == finding.category
        });
        match known {
            Some(problem) => problem.places.push(place),
            None => problems.push(Problem {
                id: finding.id.clone(),
                rule: finding.rule_id.clone(),
                message: finding.message.clone(),
                severity: finding.severity,
                category: finding.category,
                places: vec![place],
            }),
        }
    }
    problems.sort_by_key(|problem| rank(problem.severity));
    problems
}

fn rank(severity: Severity) -> u8 {
    match severity {
        Severity::Critical => 0,
        Severity::High => 1,
        Severity::Medium => 2,
        Severity::Low => 3,
        Severity::Unknown => 4,
    }
}

/// The folder at the top of the repository that holds `file`; empty for the top itself.
pub(super) fn top_folder(file: &str) -> &str {
    let file = file.trim_start_matches("./");
    file.split_once('/').map_or("", |(folder, _)| folder)
}

/// Each top folder with how many findings it has, the most first.
pub(super) fn folders(findings: &[Finding]) -> Vec<(String, u32)> {
    let mut folders: Vec<(String, u32)> = Vec::new();
    for finding in findings {
        let folder = top_folder(&finding.file_path);
        match folders.iter_mut().find(|(known, _)| known == folder) {
            Some((_, count)) => *count += 1,
            None => folders.push((folder.to_owned(), 1)),
        }
    }
    folders.sort_by(|(left, more), (right, most)| most.cmp(more).then_with(|| left.cmp(right)));
    folders
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct Filter {
    pub(super) text: String,
    pub(super) severity: Option<Severity>,
    pub(super) category: Option<Category>,
    pub(super) folder: Option<String>,
}

impl Filter {
    pub(super) fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub(super) fn shows(&self, problem: &Problem) -> bool {
        let folder = self.folder.as_deref();
        let words = fold_for_search(self.text.trim());
        let has = |text: &str| fold_for_search(text).contains(&words);
        self.severity
            .is_none_or(|severity| severity == problem.severity)
            && self
                .category
                .is_none_or(|category| category == problem.category)
            && problem
                .places
                .iter()
                .any(|place| folder.is_none_or(|folder| folder == top_folder(&place.file)))
            && (has(&problem.message) || problem.places.iter().any(|place| has(&place.file)))
    }
}

#[cfg(test)]
mod tests;
