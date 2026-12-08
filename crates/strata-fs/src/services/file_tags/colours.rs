// SPDX-License-Identifier: MIT

//! Colour tags: seven tags with fixed English names, kept in the same
//! `user.xdg.tags` list as typed tags so Dolphin shows them as plain tags.

use std::path::Path;

use rustix::io::Errno;

use super::{ATTRIBUTE, TagError, VALUE_LIMIT, parse, read, write};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TagColour {
    Red,
    Orange,
    Yellow,
    Green,
    Blue,
    Purple,
    Grey,
}

impl TagColour {
    pub const ALL: [Self; 7] = [
        Self::Red,
        Self::Orange,
        Self::Yellow,
        Self::Green,
        Self::Blue,
        Self::Purple,
        Self::Grey,
    ];

    /// The tag stored on disk, also the English message key for its label.
    pub fn name(self) -> &'static str {
        match self {
            Self::Red => "Red",
            Self::Orange => "Orange",
            Self::Yellow => "Yellow",
            Self::Green => "Green",
            Self::Blue => "Blue",
            Self::Purple => "Purple",
            Self::Grey => "Grey",
        }
    }

    /// Lower-case id for addresses and style classes.
    pub fn id(self) -> &'static str {
        match self {
            Self::Red => "red",
            Self::Orange => "orange",
            Self::Yellow => "yellow",
            Self::Green => "green",
            Self::Blue => "blue",
            Self::Purple => "purple",
            Self::Grey => "grey",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|colour| colour.id() == id)
    }

    /// A stored tag naming this colour, in any letter case; "Gray" counts as Grey.
    pub fn from_tag(tag: &str) -> Option<Self> {
        if tag.eq_ignore_ascii_case("gray") {
            return Some(Self::Grey);
        }
        Self::ALL
            .into_iter()
            .find(|colour| colour.name().eq_ignore_ascii_case(tag))
    }

    fn bit(self) -> u8 {
        1 << (self as u8)
    }
}

/// The colours one item carries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ColourSet(u8);

impl ColourSet {
    pub fn from_tags<S: AsRef<str>>(tags: &[S]) -> Self {
        let mut set = Self::default();
        for colour in tags
            .iter()
            .filter_map(|tag| TagColour::from_tag(tag.as_ref()))
        {
            set.insert(colour);
        }
        set
    }

    pub fn contains(self, colour: TagColour) -> bool {
        self.0 & colour.bit() != 0
    }

    pub fn insert(&mut self, colour: TagColour) {
        self.0 |= colour.bit();
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Colours in menu order.
    pub fn iter(self) -> impl Iterator<Item = TagColour> {
        TagColour::ALL
            .into_iter()
            .filter(move |colour| self.contains(*colour))
    }
}

/// `tags` with `colour` added or removed; other tags keep their order.
pub fn with_colour(tags: &[String], colour: TagColour, on: bool) -> Vec<String> {
    let mut kept: Vec<String> = tags
        .iter()
        .filter(|tag| TagColour::from_tag(tag) != Some(colour))
        .cloned()
        .collect();
    if on {
        kept.push(colour.name().to_owned());
    }
    kept
}

/// The colours on `path`, read without opening it or following a link, so a
/// folder listing can ask about every item cheaply.
pub fn read_colours(path: &Path) -> Result<ColourSet, TagError> {
    let mut value = vec![0; VALUE_LIMIT];
    match rustix::fs::lgetxattr(path, ATTRIBUTE, &mut value[..]) {
        Ok(length) => Ok(ColourSet::from_tags(&parse(&value[..length]))),
        Err(Errno::NODATA) => Ok(ColourSet::default()),
        Err(errno) => Err(errno.into()),
    }
}

/// Adds or removes one colour, keeping every other tag, and returns the colours left.
pub fn set_colour(path: &Path, colour: TagColour, on: bool) -> Result<ColourSet, TagError> {
    let tags = with_colour(&read(path)?, colour, on);
    write(path, &tags)?;
    Ok(ColourSet::from_tags(&tags))
}

#[cfg(test)]
mod tests;
