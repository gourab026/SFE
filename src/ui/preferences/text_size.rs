// SPDX-License-Identifier: MIT

use serde::{Deserialize, Deserializer, Serialize};

use crate::ui::keys::{
    KeyPress,
    bindings::{TEXT_LARGER, TEXT_RESET, TEXT_SMALLER},
};

/// Interface size in logical pixels; monitor scaling remains GTK's responsibility.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(transparent)]
pub struct TextSize(u32);

impl TextSize {
    pub const MIN: u32 = 8;
    pub const MAX: u32 = 48;
    pub const DEFAULT: Self = Self(13);

    pub fn new(pixels: u32) -> Self {
        Self(pixels.clamp(Self::MIN, Self::MAX))
    }

    pub fn root_font_px(self) -> u32 {
        self.0
    }

    pub fn stepped(self, delta: i32) -> Self {
        Self::new(self.0.saturating_add_signed(delta))
    }

    /// The size a text-size shortcut picks; reset returns to `reset`, the desktop's size.
    pub(in crate::ui) fn for_shortcut(self, press: &KeyPress, reset: Self) -> Option<Self> {
        if press.is(TEXT_LARGER) {
            Some(self.stepped(1))
        } else if press.is(TEXT_SMALLER) {
            Some(self.stepped(-1))
        } else if press.is(TEXT_RESET) {
            Some(reset)
        } else {
            None
        }
    }
}

impl Default for TextSize {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl<'de> Deserialize<'de> for TextSize {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Stored {
            Pixels(i64),
            Legacy(String),
        }
        Ok(match Stored::deserialize(deserializer)? {
            Stored::Pixels(value) => Self::new(value.clamp(0, i64::from(Self::MAX)) as u32),
            Stored::Legacy(value) => match value.as_str() {
                "small" => Self(11),
                "large" => Self(15),
                _ => Self::default(),
            },
        })
    }
}

/// A size stored under the old key, where the old fixed default of 13 px reads as
/// unset so existing settings follow the desktop's font size too.
pub(super) fn chosen<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<TextSize>, D::Error> {
    let size = TextSize::deserialize(deserializer)?;
    Ok((size != TextSize::DEFAULT).then_some(size))
}
