// SPDX-License-Identifier: MIT

//! How a customized folder is drawn. Looks and symbols are saved as one short string per
//! path: the color or symbol first, then `;name=value` options that differ from the default.

use super::FolderColorValue;

/// The first field of a look that keeps the theme's folder color.
const THEME_COLOR: &str = "theme";
const SUBFOLDERS: &str = "subfolders";
const MAX_LETTERS: usize = 3;
const MAX_EMOJI_BYTES: usize = 64;

macro_rules! look_options {
    ($(#[$meta:meta])* $name:ident {
        $first:ident => ($first_id:literal, $first_label:literal),
        $($variant:ident => ($id:literal, $label:literal)),+ $(,)?
    }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
        pub enum $name {
            #[default]
            $first,
            $($variant),+
        }

        impl $name {
            pub const ALL: &'static [Self] = &[Self::$first, $(Self::$variant),+];

            pub fn id(self) -> &'static str {
                match self {
                    Self::$first => $first_id,
                    $(Self::$variant => $id),+
                }
            }

            /// The English name, which is also its translation key.
            pub fn label(self) -> &'static str {
                match self {
                    Self::$first => $first_label,
                    $(Self::$variant => $label),+
                }
            }

            pub fn from_id(id: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|option| option.id() == id)
            }
        }
    };
}

look_options! {
    /// Where the second color of a two-color folder ends up.
    BlendDirection {
        Down => ("down", "Downward"),
        Across => ("across", "Sideways"),
        Diagonal => ("diagonal", "Diagonal"),
        Radial => ("radial", "From the center"),
    }
}

look_options! {
    FolderFinish {
        Matte => ("matte", "Matte"),
        Satin => ("satin", "Satin"),
        Glass => ("glass", "Glass"),
        Metal => ("metal", "Metal"),
    }
}

look_options! {
    FolderTexture {
        Smooth => ("smooth", "Smooth"),
        Stripes => ("stripes", "Stripes"),
        Dots => ("dots", "Dots"),
        Grid => ("grid", "Grid"),
        Checks => ("checks", "Checks"),
        Waves => ("waves", "Waves"),
        Wood => ("wood", "Wood"),
    }
}

look_options! {
    FolderShape {
        Classic => ("classic", "Classic"),
        Solid => ("solid", "Solid"),
        Soft => ("soft", "Soft"),
        Sharp => ("sharp", "Sharp"),
        Slim => ("slim", "Slim"),
        Open => ("open", "Open folder"),
        Binder => ("binder", "Binder"),
        Envelope => ("envelope", "Envelope"),
        Notebook => ("notebook", "Notebook"),
        Book => ("book", "Book"),
        Parcel => ("parcel", "Box"),
        Briefcase => ("briefcase", "Briefcase"),
        Vault => ("vault", "Safe"),
        Cloud => ("cloud", "Cloud"),
        Vinyl => ("vinyl", "Record"),
        Photo => ("photo", "Instant photo"),
    }
}

/// `#rgb`, `#rrggbb` or `#rrggbbaa`, lowercased.
fn parse_hex(value: &str) -> Option<String> {
    match FolderColorValue::parse(value)? {
        FolderColorValue::Custom(hex) => Some(hex),
        FolderColorValue::Preset(color) => Some(color.hex().to_owned()),
    }
}

fn push_option(text: &mut String, name: &str, value: &str) {
    text.push(';');
    text.push_str(name);
    text.push('=');
    text.push_str(value);
}

/// Everything about a folder's body: its colors, material and outline.
#[derive(Clone, Debug, Default, Eq, Hash, PartialEq)]
pub struct FolderLook {
    /// `None` follows the theme's folder color.
    pub color: Option<FolderColorValue>,
    /// The second color of a blend, as hex.
    pub end: Option<String>,
    pub direction: BlendDirection,
    pub finish: FolderFinish,
    pub texture: FolderTexture,
    pub shape: FolderShape,
    /// Folders inside this one that have no style of their own use this one's.
    pub subfolders: bool,
}

impl FolderLook {
    /// `None` when the color is unreadable; unknown options are skipped.
    pub fn parse(value: &str) -> Option<Self> {
        let mut fields = value.split(';').map(str::trim);
        let color = match fields.next()? {
            THEME_COLOR => None,
            color => Some(FolderColorValue::parse(color)?),
        };
        let mut look = Self {
            color,
            ..Self::default()
        };
        for field in fields {
            look.read_option(field);
        }
        Some(look)
    }

    fn read_option(&mut self, field: &str) {
        let (name, value) = field.split_once('=').unwrap_or((field, ""));
        match name {
            SUBFOLDERS => self.subfolders = true,
            "end" => self.end = parse_hex(value),
            "direction" => self.direction = BlendDirection::from_id(value).unwrap_or_default(),
            "finish" => self.finish = FolderFinish::from_id(value).unwrap_or_default(),
            "texture" => self.texture = FolderTexture::from_id(value).unwrap_or_default(),
            "shape" => self.shape = FolderShape::from_id(value).unwrap_or_default(),
            _ => {}
        }
    }

    /// `None` for the default look, which needs no saved entry.
    pub fn to_preference_string(&self) -> Option<String> {
        if *self == Self::default() {
            return None;
        }
        let mut text = self.color.as_ref().map_or_else(
            || THEME_COLOR.to_owned(),
            FolderColorValue::to_preference_string,
        );
        if let Some(end) = &self.end {
            push_option(&mut text, "end", end);
        }
        for (name, value, default) in [
            (
                "direction",
                self.direction.id(),
                BlendDirection::default().id(),
            ),
            ("finish", self.finish.id(), FolderFinish::default().id()),
            ("texture", self.texture.id(), FolderTexture::default().id()),
            ("shape", self.shape.id(), FolderShape::default().id()),
        ] {
            if value != default {
                push_option(&mut text, name, value);
            }
        }
        if self.subfolders {
            text.push(';');
            text.push_str(SUBFOLDERS);
        }
        Some(text)
    }

    /// Whether a saved value passes its style on to the folders inside.
    pub fn covers_subfolders(value: &str) -> bool {
        value.split(';').skip(1).any(|field| field == SUBFOLDERS)
    }

    /// Whether only the color may differ from a plain folder.
    pub fn is_plain(&self) -> bool {
        self.end.is_none()
            && self.finish == FolderFinish::default()
            && self.texture == FolderTexture::default()
            && self.shape == FolderShape::default()
    }
}

/// What is drawn on a folder.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum SymbolKind {
    Icon(String),
    Emoji(String),
    Letters(String),
    /// A picture SFE keeps its own copy of, by content hash.
    Picture(String),
}

impl SymbolKind {
    fn parse(value: &str) -> Option<Self> {
        if let Some(emoji) = value.strip_prefix("emoji:") {
            return valid_emoji(emoji).then(|| Self::Emoji(emoji.to_owned()));
        }
        if let Some(letters) = value.strip_prefix("text:") {
            return Self::letters(letters);
        }
        if let Some(id) = value.strip_prefix("picture:") {
            return valid_picture_id(id).then(|| Self::Picture(id.to_owned()));
        }
        (!value.is_empty() && !value.contains(':')).then(|| Self::Icon(value.to_owned()))
    }

    /// Up to three characters; `;` separates saved options, so it cannot be one of them.
    pub fn letters(text: &str) -> Option<Self> {
        let text: String = text
            .trim()
            .chars()
            .filter(|character| !character.is_control() && *character != ';')
            .take(MAX_LETTERS)
            .collect();
        (!text.is_empty()).then_some(Self::Letters(text))
    }
}

fn valid_emoji(emoji: &str) -> bool {
    !emoji.is_empty()
        && emoji.len() <= MAX_EMOJI_BYTES
        && !emoji
            .chars()
            .any(|character| character.is_control() || character == ';')
}

/// Picture names become file names, so only lowercase hex digits are accepted.
fn valid_picture_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// A symbol and how it sits on the folder.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct FolderSymbol {
    pub kind: SymbolKind,
    /// Percent of the symbol's usual size.
    pub size: i32,
    /// Percent of the folder's width and height, from the usual spot.
    pub x: i32,
    pub y: i32,
    /// Degrees clockwise.
    pub angle: i32,
    /// `None` picks a light or dark symbol to suit the folder.
    pub ink: Option<String>,
    /// A picture replaces the folder instead of covering its front.
    pub whole: bool,
}

impl FolderSymbol {
    pub const SIZES: (i32, i32) = (50, 170);
    pub const OFFSETS: (i32, i32) = (-30, 30);
    pub const ANGLES: (i32, i32) = (-180, 180);

    pub fn new(kind: SymbolKind) -> Self {
        Self {
            kind,
            size: 100,
            x: 0,
            y: 0,
            angle: 0,
            ink: None,
            whole: false,
        }
    }

    /// Only the shape is checked here; whether a named icon is offered is up to the caller.
    pub fn parse(value: &str) -> Option<Self> {
        let mut fields = value.split(';');
        let mut symbol = Self::new(SymbolKind::parse(fields.next()?)?);
        for field in fields {
            symbol.read_option(field.trim());
        }
        Some(symbol)
    }

    fn read_option(&mut self, field: &str) {
        let (name, value) = field.split_once('=').unwrap_or((field, ""));
        let number = |(low, high): (i32, i32), fallback: i32| {
            value
                .parse::<i32>()
                .map_or(fallback, |number| number.clamp(low, high))
        };
        match name {
            "size" => self.size = number(Self::SIZES, 100),
            "x" => self.x = number(Self::OFFSETS, 0),
            "y" => self.y = number(Self::OFFSETS, 0),
            "angle" => self.angle = number(Self::ANGLES, 0),
            "ink" => self.ink = parse_hex(value),
            "whole" => self.whole = true,
            _ => {}
        }
    }

    pub fn to_preference_string(&self) -> String {
        let mut text = match &self.kind {
            SymbolKind::Icon(name) => name.clone(),
            SymbolKind::Emoji(emoji) => format!("emoji:{emoji}"),
            SymbolKind::Letters(letters) => format!("text:{letters}"),
            SymbolKind::Picture(id) => format!("picture:{id}"),
        };
        for (name, value, default) in [
            ("size", self.size, 100),
            ("x", self.x, 0),
            ("y", self.y, 0),
            ("angle", self.angle, 0),
        ] {
            if value != default {
                push_option(&mut text, name, &value.to_string());
            }
        }
        if let Some(ink) = &self.ink {
            push_option(&mut text, "ink", ink);
        }
        if self.whole {
            text.push_str(";whole");
        }
        text
    }

    /// The same placement with another symbol.
    pub fn with_kind(&self, kind: SymbolKind) -> Self {
        Self {
            kind,
            ..self.clone()
        }
    }

    /// An icon or emoji at its usual size, spot and color.
    pub fn is_plain(&self) -> bool {
        matches!(self.kind, SymbolKind::Icon(_) | SymbolKind::Emoji(_))
            && *self == Self::new(self.kind.clone())
    }
}

/// Whether `name` matches a folder-name rule: case is ignored and `*` stands for any text.
pub fn folder_rule_matches(pattern: &str, name: &str) -> bool {
    let (pattern, name) = (pattern.to_lowercase(), name.to_lowercase());
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or_default();
    let Some(mut rest) = name.strip_prefix(first) else {
        return false;
    };
    let mut parts = parts.peekable();
    if parts.peek().is_none() {
        return rest.is_empty();
    }
    while let Some(part) = parts.next() {
        if parts.peek().is_none() {
            return rest.ends_with(part);
        }
        let Some(start) = rest.find(part) else {
            return false;
        };
        rest = &rest[start + part.len()..];
    }
    true
}

#[cfg(test)]
mod tests;
