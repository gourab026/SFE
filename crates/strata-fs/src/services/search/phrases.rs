// SPDX-License-Identifier: MIT

//! Reads "PDFs from last week over 10 MB" as filters. The words come from the
//! translation catalogs, always together with the English ones.

use std::ops::Range;

use super::filters::{DateFilter, KindFilter, SearchFilters, SizeFilter};

const NUMBER: &str = "{n}";
const SIZE: &str = "{size}";

/// Every phrase list in the catalogs, by the end of its `search_words.` key.
const LISTS: [(&str, Meaning); 25] = [
    ("folders", Meaning::Kind(KindFilter::Folders)),
    ("images", Meaning::Kind(KindFilter::Images)),
    ("videos", Meaning::Kind(KindFilter::Videos)),
    ("audio", Meaning::Kind(KindFilter::Audio)),
    ("documents", Meaning::Kind(KindFilter::Documents)),
    ("pdf", Meaning::Kind(KindFilter::Pdf)),
    ("spreadsheets", Meaning::Kind(KindFilter::Spreadsheets)),
    ("presentations", Meaning::Kind(KindFilter::Presentations)),
    ("archives", Meaning::Kind(KindFilter::Archives)),
    ("code", Meaning::Kind(KindFilter::Code)),
    ("today", Meaning::Date(DateFilter::Today)),
    ("yesterday", Meaning::Date(DateFilter::Yesterday)),
    ("last_week", Meaning::Date(DateFilter::Days(7))),
    ("last_month", Meaning::Date(DateFilter::Days(30))),
    ("this_year", Meaning::Date(DateFilter::ThisYear)),
    ("last_year", Meaning::Date(DateFilter::LastYear)),
    ("last_days", Meaning::LastDays(1)),
    ("last_weeks", Meaning::LastDays(7)),
    ("last_months", Meaning::LastDays(30)),
    ("over", Meaning::Over),
    ("under", Meaning::Under),
    ("filler", Meaning::Filler),
    ("symbols_over", Meaning::Over),
    ("symbols_under", Meaning::Under),
    ("symbols_filler", Meaning::Filler),
];

const UNITS: [(&str, u64); 24] = [
    ("kib", 1 << 10),
    ("mib", 1 << 20),
    ("gib", 1 << 30),
    ("tib", 1 << 40),
    ("kb", 1_000),
    ("mb", 1_000_000),
    ("gb", 1_000_000_000),
    ("tb", 1_000_000_000_000),
    ("ko", 1_000),
    ("mo", 1_000_000),
    ("go", 1_000_000_000),
    ("to", 1_000_000_000_000),
    ("кб", 1_000),
    ("мб", 1_000_000),
    ("гб", 1_000_000_000),
    ("тб", 1_000_000_000_000),
    ("kilobytes", 1_000),
    ("megabytes", 1_000_000),
    ("gigabytes", 1_000_000_000),
    ("megabyte", 1_000_000),
    ("gigabyte", 1_000_000_000),
    ("megs", 1_000_000),
    ("gigs", 1_000_000_000),
    ("bytes", 1),
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Meaning {
    Kind(KindFilter),
    Date(DateFilter),
    /// A count of periods this many days long.
    LastDays(u32),
    Over,
    Under,
    Filler,
}

#[derive(Debug)]
enum Part {
    Text(Vec<char>),
    Number,
    Size,
}

/// The phrases of the current language and of English.
#[derive(Debug)]
pub struct SearchPhrases {
    phrases: Vec<(Vec<Part>, Meaning)>,
}

/// What a query asks for once its filter words are taken out.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ReadQuery {
    pub text: String,
    pub filters: SearchFilters,
}

struct Found {
    range: Range<usize>,
    filter: Filter,
}

#[derive(Clone, Copy)]
enum Filter {
    Kind(KindFilter),
    Date(DateFilter),
    Size(SizeFilter),
}

impl SearchPhrases {
    pub fn new(lookup: impl Fn(&str) -> [String; 2]) -> Self {
        let mut phrases = Vec::new();
        for (list, meaning) in LISTS {
            let words = match list {
                "symbols_over" => vec![">{size}".to_owned(), "> {size}".to_owned()],
                "symbols_under" => vec!["<{size}".to_owned(), "< {size}".to_owned()],
                "symbols_filler" => vec![",".to_owned()],
                _ => lookup(&format!("search_words.{list}")).to_vec(),
            };
            for phrase in words.iter().flat_map(|words| words.split('|')) {
                let parts = parts(phrase.trim());
                if !parts.is_empty() {
                    phrases.push((parts, meaning));
                }
            }
        }
        Self { phrases }
    }

    /// Words in quotation marks are never read as filters. Neither is a type on its
    /// own, because a name search already finds "pdf" and "music".
    pub fn read(&self, query: &str) -> ReadQuery {
        let text = Folded::new(query);
        let mut found = self.find(&text);
        let dated_or_sized = found
            .iter()
            .any(|found| !matches!(found.filter, Filter::Kind(_)));
        if !dated_or_sized {
            found.clear();
        }
        let mut filters = SearchFilters::default();
        for found in &found {
            found.filter.add_to(&mut filters);
        }
        filters.kinds.sort_unstable();
        filters.kinds.dedup();
        ReadQuery {
            text: self.without(query, &text, &found),
            filters,
        }
    }

    fn find(&self, text: &Folded) -> Vec<Found> {
        let mut found: Vec<Found> = Vec::new();
        let mut position = 0;
        while position < text.chars.len() {
            if let Some(end) = text.quote_end(position) {
                position = end;
                continue;
            }
            match self.longest_filter(text, position) {
                Some(next) if !found.iter().any(|known| known.filter.excludes(next.filter)) => {
                    position = next.range.end;
                    found.push(next);
                }
                _ => position += 1,
            }
        }
        found
    }

    fn longest_filter(&self, text: &Folded, start: usize) -> Option<Found> {
        self.phrases
            .iter()
            .filter_map(|(parts, meaning)| {
                let (end, value) = text.match_parts(parts, start)?;
                Some(Found {
                    range: start..end,
                    filter: meaning.filter(value)?,
                })
            })
            .max_by_key(|found| found.range.end)
    }

    /// `query` without the filter words and the small words that led to them.
    fn without(&self, query: &str, text: &Folded, found: &[Found]) -> String {
        let mut kept = String::new();
        let mut position = 0;
        for (index, phrase) in found.iter().enumerate() {
            let start = self.skip_fillers_before(text, phrase.range.start, position);
            kept.push_str(text.original(query, position..start));
            kept.push(' ');
            let next = found
                .get(index + 1)
                .map_or(text.chars.len(), |next| next.range.start);
            position = self.skip_fillers_after(text, phrase.range.end, next);
        }
        let rest = position.min(text.chars.len())..text.chars.len();
        kept.push_str(text.original(query, rest));
        if found.is_empty() && !text.has_quotes() {
            return query.trim().to_owned();
        }
        unquoted(&kept)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn filler_ends(&self, text: &Folded, start: usize) -> Option<usize> {
        self.phrases
            .iter()
            .filter(|(_, meaning)| *meaning == Meaning::Filler)
            .filter_map(|(parts, _)| text.match_parts(parts, start).map(|(end, _)| end))
            .max()
    }

    fn skip_fillers_after(&self, text: &Folded, mut end: usize, ceiling: usize) -> usize {
        while let Some(next) = self
            .filler_ends(text, text.skip_spaces(end))
            .filter(|next| *next <= ceiling)
        {
            end = next;
        }
        end
    }

    fn skip_fillers_before(&self, text: &Folded, start: usize, floor: usize) -> usize {
        let mut start = start;
        while let Some(before) = (floor..start).find(|&candidate| {
            self.filler_ends(text, candidate)
                .is_some_and(|end| text.skip_spaces(end) == start)
        }) {
            start = before;
        }
        start
    }
}

impl Meaning {
    fn filter(self, value: Option<u64>) -> Option<Filter> {
        Some(match self {
            Self::Kind(kind) => Filter::Kind(kind),
            Self::Date(date) => Filter::Date(date),
            Self::LastDays(days) => {
                let count = u32::try_from(value?).ok().filter(|count| *count > 0)?;
                Filter::Date(DateFilter::Days(count.checked_mul(days)?))
            }
            Self::Over => Filter::Size(SizeFilter::over(value?)),
            Self::Under => Filter::Size(SizeFilter::under(value?)),
            Self::Filler => return None,
        })
    }
}

impl Filter {
    /// One date and one limit at each end; types add up.
    fn excludes(self, other: Self) -> bool {
        match (self, other) {
            (Self::Date(_), Self::Date(_)) => true,
            (Self::Size(size), Self::Size(other)) => size.min.is_some() == other.min.is_some(),
            _ => false,
        }
    }

    fn add_to(self, filters: &mut SearchFilters) {
        match self {
            Self::Kind(kind) => filters.kinds.push(kind),
            Self::Date(date) => filters.changed = Some(date),
            Self::Size(size) => {
                let known = filters.size.get_or_insert_default();
                known.min = known.min.or(size.min);
                known.max = known.max.or(size.max);
            }
        }
    }
}

fn parts(phrase: &str) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut rest = phrase;
    while !rest.is_empty() {
        let next = [(NUMBER, Part::Number), (SIZE, Part::Size)]
            .into_iter()
            .filter_map(|(name, part)| rest.find(name).map(|at| (at, name.len(), part)))
            .min_by_key(|(at, ..)| *at);
        let (text, after) = match &next {
            Some((at, length, _)) => (&rest[..*at], &rest[at + length..]),
            None => (rest, ""),
        };
        if !text.is_empty() {
            parts.push(Part::Text(
                text.chars().flat_map(char::to_lowercase).collect(),
            ));
        }
        parts.extend(next.map(|(.., part)| part));
        rest = after;
    }
    parts
}

/// A query in lower case that remembers where each letter came from.
struct Folded {
    chars: Vec<char>,
    offsets: Vec<usize>,
}

impl Folded {
    fn new(text: &str) -> Self {
        let mut chars = Vec::new();
        let mut offsets = Vec::new();
        for (offset, character) in text.char_indices() {
            for lower in character.to_lowercase() {
                chars.push(lower);
                offsets.push(offset);
            }
        }
        offsets.push(text.len());
        Self { chars, offsets }
    }

    fn original<'a>(&self, text: &'a str, range: Range<usize>) -> &'a str {
        &text[self.offsets[range.start]..self.offsets[range.end]]
    }

    fn has_quotes(&self) -> bool {
        (0..self.chars.len()).any(|position| self.quote_end(position).is_some())
    }

    /// Where the quotation that starts at `position` ends.
    fn quote_end(&self, position: usize) -> Option<usize> {
        if self.chars.get(position) != Some(&'"') {
            return None;
        }
        let length = self.chars[position + 1..]
            .iter()
            .position(|character| *character == '"')?;
        Some(position + length + 2)
    }

    fn skip_spaces(&self, mut position: usize) -> usize {
        while self.chars.get(position).is_some_and(|c| c.is_whitespace()) {
            position += 1;
        }
        position
    }

    /// Where `parts` end if they stand at `start` as words of their own, and their value.
    fn match_parts(&self, parts: &[Part], start: usize) -> Option<(usize, Option<u64>)> {
        let mut end = start;
        let mut value = None;
        for part in parts {
            match part {
                Part::Text(text) => end = self.match_text(text, end)?,
                Part::Number => {
                    let (after, digits) = self.digits(end)?;
                    value = Some(digits.parse().ok()?);
                    end = after;
                }
                Part::Size => {
                    let (after, bytes) = self.size(end)?;
                    value = Some(bytes);
                    end = after;
                }
            }
        }
        (self.is_word_edge(start) && self.is_word_edge(end)).then_some((end, value))
    }

    /// A space in `text` stands for any run of spaces.
    fn match_text(&self, text: &[char], start: usize) -> Option<usize> {
        let mut position = start;
        for wanted in text {
            if wanted.is_whitespace() {
                let after = self.skip_spaces(position);
                if after == position {
                    return None;
                }
                position = after;
            } else if self.chars.get(position) == Some(wanted) {
                position += 1;
            } else {
                return None;
            }
        }
        Some(position)
    }

    fn digits(&self, start: usize) -> Option<(usize, String)> {
        let digits: String = self.chars[start.min(self.chars.len())..]
            .iter()
            .take_while(|character| character.is_ascii_digit())
            .collect();
        (!digits.is_empty()).then(|| (start + digits.len(), digits))
    }

    fn size(&self, start: usize) -> Option<(usize, u64)> {
        let (mut end, mut number) = self.digits(start)?;
        if matches!(self.chars.get(end), Some('.' | ','))
            && let Some((after, fraction)) = self.digits(end + 1)
        {
            number = format!("{number}.{fraction}");
            end = after;
        }
        let unit_start = self.skip_spaces(end);
        let (length, unit) = UNITS
            .iter()
            .filter(|(name, _)| {
                name.chars().enumerate().all(|(index, character)| {
                    self.chars.get(unit_start + index) == Some(&character)
                })
            })
            .map(|(name, bytes)| (name.chars().count(), *bytes))
            .max()?;
        let bytes = number.parse::<f64>().ok()? * unit as f64;
        Some((unit_start + length, bytes as u64))
    }

    /// Scripts written without spaces have no word edges to respect.
    fn is_word_edge(&self, position: usize) -> bool {
        let (Some(before), Some(after)) = (
            position.checked_sub(1).and_then(|at| self.chars.get(at)),
            self.chars.get(position),
        ) else {
            return true;
        };
        [before, after].into_iter().any(|character| {
            character.is_whitespace() || *character == ',' || is_written_without_spaces(*character)
        })
    }
}

fn is_written_without_spaces(character: char) -> bool {
    matches!(character, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{ac00}'..='\u{d7af}')
}

fn unquoted(text: &str) -> String {
    let mut pieces = text.split('"').collect::<Vec<_>>();
    // An odd quotation mark is part of the text.
    let last = (pieces.len() % 2 == 0).then(|| pieces.pop()).flatten();
    let mut plain = pieces.concat();
    if let Some(last) = last {
        plain.push('"');
        plain.push_str(last);
    }
    plain
}

#[cfg(test)]
mod tests;
