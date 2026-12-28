// SPDX-License-Identifier: MIT

//! File names made from the text in a picture.

use std::collections::HashSet;

use super::split_extension;

const MAX_CHARS: usize = 60;
/// A title is near the top; the rest is what it is about.
const LINES: usize = 12;
/// Shorter lines are mostly clocks, buttons and page numbers.
const TITLE_LETTERS: usize = 10;
const LEAST_LETTERS: usize = 4;

/// The first line that reads like a title, or else the wordiest one.
fn title_of(text: &str) -> Option<String> {
    let lines: Vec<String> = text
        .lines()
        .map(clean)
        .filter(|line| !line.is_empty())
        .take(LINES)
        .collect();
    let letters = |line: &str| line.chars().filter(|c| c.is_alphabetic()).count();
    let reads_well = |line: &&String| letters(line) * 2 >= line.chars().count();
    let title = lines
        .iter()
        .filter(reads_well)
        .find(|line| letters(line) >= TITLE_LETTERS)
        .or_else(|| {
            lines
                .iter()
                .filter(reads_well)
                .max_by_key(|line| letters(line))
        })?;
    (letters(title) >= LEAST_LETTERS).then(|| shorten(title))
}

/// Without what a file name can't hold, here or on a USB stick.
fn clean(line: &str) -> String {
    let kept: String = line
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let words: Vec<&str> = kept.split_whitespace().collect();
    words
        .join(" ")
        .trim_matches(|c: char| !c.is_alphanumeric() && !")]!".contains(c))
        .to_owned()
}

fn shorten(title: &str) -> String {
    if title.chars().count() <= MAX_CHARS {
        return title.to_owned();
    }
    let cut: String = title.chars().take(MAX_CHARS).collect();
    match cut.rfind(' ') {
        Some(space) if cut[..space].chars().count() > MAX_CHARS / 2 => cut[..space].to_owned(),
        _ => cut,
    }
}

/// A name for each of `names` from its text in `texts`, keeping the extension. Without a
/// usable text the name stays. No name is given twice or taken from the folder.
pub fn names_from_text(
    names: &[String],
    texts: &[Option<String>],
    folder: &HashSet<String>,
) -> Vec<String> {
    let mut used = HashSet::new();
    names
        .iter()
        .enumerate()
        .map(|(index, name)| {
            let title = texts
                .get(index)
                .and_then(Option::as_deref)
                .and_then(title_of);
            let Some(title) = title else {
                return name.clone();
            };
            let (_, extension) = split_extension(name);
            let wanted = (1..)
                .map(|number| match number {
                    1 => format!("{title}{extension}"),
                    _ => format!("{title} {number}{extension}"),
                })
                .find(|wanted| {
                    wanted == name || (!folder.contains(wanted) && !used.contains(wanted))
                })
                .unwrap_or_else(|| name.clone());
            used.insert(wanted.clone());
            wanted
        })
        .collect()
}
