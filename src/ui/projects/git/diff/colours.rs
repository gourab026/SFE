// SPDX-License-Identifier: MIT

//! Colours the code of a diff, and marks the part of a line that changed.

use std::{ops::Range, path::Path};

use gtk::{gdk, pango, prelude::*};
use sourceview5::prelude::*;

use super::lines::{Row, RowKind};
use crate::{
    services::git::LineKind,
    ui::theme::{new_source_buffer, source_languages},
};

/// Finding the colours of a longer comparison would hold up scrolling.
const MOST_COLOURED: usize = 5000;
/// Lines that share less than one part in this many are different lines.
const LEAST_SHARED: usize = 4;
const MARK_ALPHA: u16 = u16::MAX / 10 * 3;

/// Holds the text of both versions, as code can only be coloured in its context.
pub(super) struct Colours {
    versions: [sourceview5::Buffer; 2],
    rows: Vec<Place>,
}

struct Place {
    /// The version and the line in it.
    line: Option<(usize, i32)>,
    mark: Option<(Range<usize>, &'static str)>,
}

impl Colours {
    pub(super) fn new(rows: &[Row], path: &Path) -> Self {
        let versions = [new_source_buffer(), new_source_buffer()];
        let language = (!rows.is_empty() && rows.len() <= MOST_COLOURED)
            .then(|| source_languages().guess_language(Some(path), None))
            .flatten();
        let mut texts = [String::new(), String::new()];
        let mut lines = [0, 0];
        let mut places = Vec::with_capacity(rows.len());
        for (row, mark) in rows.iter().zip(marks_of(rows)) {
            let (shown, others) = match row.kind {
                RowKind::Block => (None, [false, false]),
                RowKind::Line { kind, .. } => match kind {
                    LineKind::Removed => (Some(0), [true, false]),
                    LineKind::Added => (Some(1), [false, true]),
                    LineKind::Same => (Some(1), [true, true]),
                },
                RowKind::Plain { .. } => (Some(1), [false, true]),
            };
            let colour = match shown {
                Some(0) => "strata_tag_red",
                _ => "strata_tag_green",
            };
            places.push(Place {
                line: shown
                    .filter(|_| language.is_some())
                    .map(|version| (version, lines[version])),
                mark: mark.map(|mark| (mark, colour)),
            });
            for version in (0..2).filter(|version| others[*version]) {
                texts[version].extend(row.text.chars().map(on_one_line));
                texts[version].push('\n');
                lines[version] += 1;
            }
        }
        if let Some(language) = &language {
            for (buffer, text) in versions.iter().zip(&texts) {
                buffer.set_language(Some(language));
                buffer.set_text(text);
            }
        }
        Self {
            versions,
            rows: places,
        }
    }

    pub(super) fn connect_theme_changed(&self, run: impl Fn() + Clone + 'static) {
        for buffer in &self.versions {
            let run = run.clone();
            buffer.connect_style_scheme_notify(move |_| run());
        }
    }

    /// Those of row number `index`, for a label in the place of `widget`.
    pub(super) fn of(&self, index: usize, widget: &gtk::Widget) -> Option<pango::AttrList> {
        let place = self.rows.get(index)?;
        let list = pango::AttrList::new();
        if let Some((version, line)) = place.line {
            add_syntax(&list, &self.versions[version], line);
        }
        if let Some((mark, name)) = &place.mark
            && let Some(colour) = theme_colour(widget, name)
        {
            let (red, green, blue) = channels(&colour);
            insert(
                &list,
                pango::AttrColor::new_background(red, green, blue),
                mark,
            );
            insert(
                &list,
                pango::AttrInt::new_background_alpha(MARK_ALPHA),
                mark,
            );
        }
        Some(list)
    }
}

/// A text buffer also starts a new line at these.
fn on_one_line(letter: char) -> char {
    match letter {
        '\r' | '\n' => ' ',
        // As long as the one it replaces.
        '\u{2029}' => '\u{2003}',
        other => other,
    }
}

fn add_syntax(list: &pango::AttrList, buffer: &sourceview5::Buffer, line: i32) {
    let Some(mut at) = buffer.iter_at_line(line) else {
        return;
    };
    let mut end = at;
    if !end.ends_line() {
        end.forward_to_line_end();
    }
    buffer.ensure_highlight(&at, &end);
    while at < end {
        let mut next = at;
        if !next.forward_to_tag_toggle(None::<&gtk::TextTag>) || next > end {
            next = end;
        }
        let tags = at.tags();
        let mut tags = tags.iter().rev().filter(|tag| tag.is_foreground_set());
        if let Some(colour) = tags.next().and_then(TextTagExt::foreground_rgba) {
            let (red, green, blue) = channels(&colour);
            let range = position(&at)..position(&next);
            insert(
                list,
                pango::AttrColor::new_foreground(red, green, blue),
                &range,
            );
        }
        at = next;
    }
}

fn position(at: &gtk::TextIter) -> usize {
    usize::try_from(at.line_index()).unwrap_or_default()
}

fn insert(list: &pango::AttrList, attribute: impl Into<pango::Attribute>, range: &Range<usize>) {
    let mut attribute = attribute.into();
    attribute.set_start_index(u32::try_from(range.start).unwrap_or(u32::MAX));
    attribute.set_end_index(u32::try_from(range.end).unwrap_or(u32::MAX));
    list.insert(attribute);
}

fn channels(colour: &gdk::RGBA) -> (u16, u16, u16) {
    let channel = |value: f32| (value.clamp(0.0, 1.0) * f32::from(u16::MAX)) as u16;
    (
        channel(colour.red()),
        channel(colour.green()),
        channel(colour.blue()),
    )
}

#[expect(
    deprecated,
    reason = "GTK exposes named theme colors through StyleContext"
)]
fn theme_colour(widget: &gtk::Widget, name: &str) -> Option<gdk::RGBA> {
    widget.style_context().lookup_color(name)
}

/// What changed inside each row whose line has a counterpart in the other version.
fn marks_of(rows: &[Row]) -> Vec<Option<Range<usize>>> {
    let mut marks = vec![None; rows.len()];
    let kind_at = |index: usize| match rows.get(index).map(|row| row.kind) {
        Some(RowKind::Line { kind, .. }) => Some(kind),
        _ => None,
    };
    let run = |from: usize, kind: LineKind| {
        (from..rows.len())
            .take_while(|index| kind_at(*index) == Some(kind))
            .count()
    };
    let mut index = 0;
    while index < rows.len() {
        let removed = run(index, LineKind::Removed);
        let added = run(index + removed, LineKind::Added);
        if removed == added {
            for old in index..index + removed {
                let new = old + removed;
                if let Some((before, after)) = changed_part(&rows[old].text, &rows[new].text) {
                    marks[old] = Some(before).filter(|part| !part.is_empty());
                    marks[new] = Some(after).filter(|part| !part.is_empty());
                }
            }
        }
        index += (removed + added).max(1);
    }
    marks
}

/// Leaves out what both lines start and end with. `None` for lines that have little
/// in common.
fn changed_part(old: &str, new: &str) -> Option<(Range<usize>, Range<usize>)> {
    let same = |(a, b): &(char, char)| a == b;
    let start: usize = old
        .chars()
        .zip(new.chars())
        .take_while(same)
        .map(|(letter, _)| letter.len_utf8())
        .sum();
    let end: usize = old[start..]
        .chars()
        .rev()
        .zip(new[start..].chars().rev())
        .take_while(same)
        .map(|(letter, _)| letter.len_utf8())
        .sum();
    let letters = |text: &str| text.chars().filter(|c| !c.is_whitespace()).count();
    let shared = letters(&old[..start]) + letters(&old[old.len() - end..]);
    let longest = letters(old).max(letters(new));
    (shared > 0 && shared * LEAST_SHARED >= longest)
        .then(|| (start..old.len() - end, start..new.len() - end))
}

#[cfg(test)]
mod tests;
