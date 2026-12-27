// SPDX-License-Identifier: MIT

//! Reads the parts out of the texts the service sends. None of them is ever markup.

/// The one website the details of a known vulnerability are opened on.
const ADVISORIES: &str = "https://avd.aquasec.com/";
/// Dots that do not end a sentence.
const ABBREVIATIONS: [&str; 4] = ["e.g.", "i.e.", "etc.", "vs."];

/// A dependency with a known vulnerability.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Package<'a> {
    pub(super) name: &'a str,
    pub(super) installed: Option<&'a str>,
    pub(super) fixed: Option<&'a str>,
    pub(super) advisory: Option<Advisory<'a>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Advisory<'a> {
    pub(super) id: &'a str,
    pub(super) address: &'a str,
}

impl<'a> Package<'a> {
    pub(super) fn read(message: &'a str) -> Option<Self> {
        let field = |name: &str| {
            message.lines().find_map(|line| {
                let value = line.trim().strip_prefix(name)?.strip_prefix(':')?.trim();
                (!value.is_empty()).then_some(value)
            })
        };
        Some(Self {
            name: field("Package")?,
            installed: field("Installed Version"),
            fixed: field("Fixed Version"),
            advisory: field("Link").and_then(Advisory::read),
        })
    }
}

impl<'a> Advisory<'a> {
    /// Reads `[CVE-2026-1](https://…)`, and nothing that leads anywhere else.
    fn read(link: &'a str) -> Option<Self> {
        let (id, address) = link.strip_prefix('[')?.split_once("](")?;
        let address = address.strip_suffix(')')?;
        let is_id = !id.is_empty()
            && id
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || character == '-');
        let is_known = address.starts_with(ADVISORIES)
            && address
                .chars()
                .all(|character| character.is_ascii_graphic());
        (is_id && is_known).then_some(Self { id, address })
    }
}

/// `WHY:` and `FIX:` parts of a suggestion. One without them is all fix.
pub(super) fn why_and_fix(suggestion: &str) -> (&str, &str) {
    let suggestion = suggestion.trim();
    let marker = suggestion
        .match_indices("FIX:")
        .map(|(at, _)| at)
        .find(|at| *at == 0 || suggestion[..*at].ends_with('\n'));
    let (why, fix) = match marker {
        Some(at) => (&suggestion[..at], &suggestion[at + "FIX:".len()..]),
        None => ("", suggestion),
    };
    let why = why.trim();
    let why = why.strip_prefix("WHY:").unwrap_or(why).trim();
    match fix.trim() {
        "" => ("", suggestion),
        fix => (why, fix),
    }
}

/// The steps of a fix, one from each line or sentence. What cannot be cut safely stays
/// in one piece.
pub(super) fn steps(fix: &str) -> Vec<&str> {
    let whole = || vec![fix.trim()];
    if fix.contains("```") || !fix.matches('`').count().is_multiple_of(2) {
        return whole();
    }
    let lines: Vec<_> = fix
        .lines()
        .map(|line| without_marker(line.trim()))
        .filter(|line| !line.is_empty())
        .collect();
    match lines.as_slice() {
        [] => whole(),
        [line] => sentences(line),
        _ => lines,
    }
}

/// A line of a list without its `1.`, `2)`, `-` or `*`.
fn without_marker(line: &str) -> &str {
    let after_number = line.trim_start_matches(|character: char| character.is_ascii_digit());
    let rest = if after_number.len() < line.len() {
        after_number.strip_prefix(['.', ')'])
    } else {
        line.strip_prefix(['-', '*', '•'])
    };
    rest.filter(|rest| rest.starts_with(char::is_whitespace))
        .map_or(line, str::trim)
}

fn sentences(text: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let (mut start, mut in_code) = (0, false);
    for (at, character) in text.char_indices() {
        in_code ^= character == '`';
        let end = at + character.len_utf8();
        if !in_code && matches!(character, '.' | '!' | '?') && ends_sentence(text, start, end) {
            found.push(text[start..end].trim());
            start = end;
        }
    }
    let rest = text[start..].trim();
    if !rest.is_empty() {
        found.push(rest);
    }
    found
}

fn ends_sentence(text: &str, start: usize, end: usize) -> bool {
    let after = &text[end..];
    let next = after.trim_start().chars().next();
    let starts_another = after.starts_with(char::is_whitespace)
        && next.is_some_and(|next| next.is_uppercase() || next == '`');
    let word = text[start..end].rsplit(char::is_whitespace).next();
    starts_another && !word.is_some_and(|word| ABBREVIATIONS.contains(&word))
}

/// The text without its backticks, and where in it there was code, in bytes.
pub(super) fn code_in(text: &str) -> (String, Vec<std::ops::Range<usize>>) {
    if !text.matches('`').count().is_multiple_of(2) || text.contains("``") {
        return (text.to_owned(), Vec::new());
    }
    let (mut plain, mut code) = (String::new(), Vec::new());
    for (index, part) in text.split('`').enumerate() {
        let start = plain.len();
        plain.push_str(part);
        if index % 2 == 1 {
            code.push(start..plain.len());
        }
    }
    (plain, code)
}

#[cfg(test)]
mod tests;
