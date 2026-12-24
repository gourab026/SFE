// SPDX-License-Identifier: MIT

//! What a pixel theme sets beyond its colors: icons, corners, font and text size. A look
//! is laid over the saved preferences each time a theme is applied and is never written
//! to them, so any other theme brings the user's own choices back.

mod stylesheet;

use std::cell::Cell;

use serde::Deserialize;

use super::ThemeManager;
use crate::assets::pixel::{FileColors, entry::Kind};
use crate::ui::preferences::{PreferenceManager, TextSize, desktop_text_scale_factor};

thread_local! {
    static ACTIVE: Cell<Option<Look>> = const { Cell::new(None) };
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum Look {
    #[serde(rename = "pixel")]
    Pixel,
    #[serde(rename = "8bit")]
    EightBit,
}

/// The part of a pixel theme that its color tokens cannot hold.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct ThemeLook {
    pub kind: Look,
    /// Buttons, fields and menus, which stand out from the panels behind them.
    raised: String,
    folder: (String, String),
    document: (String, String),
    picture: (String, String),
    video: (String, String),
    audio: (String, String),
    archive: (String, String),
    code: (String, String),
}

impl ThemeLook {
    pub(super) fn file_colors(&self, background: &str) -> FileColors {
        FileColors {
            background: background.to_owned(),
            kinds: Kind::ALL.map(|kind| {
                let colors = match kind {
                    Kind::Folder => &self.folder,
                    Kind::Document => &self.document,
                    Kind::Picture => &self.picture,
                    Kind::Video => &self.video,
                    Kind::Audio => &self.audio,
                    Kind::Archive => &self.archive,
                    Kind::Code => &self.code,
                };
                colors.clone()
            }),
        }
    }
}

/// The pixel font is only sharp at its own size or a whole multiple of it.
const EIGHT_BIT_PX: f64 = 13.0;
/// From this size on, twice the font's own size is nearer to what the user asked for.
const EIGHT_BIT_DOUBLE_FROM_PX: f64 = 20.0;
pub(in crate::ui) const EIGHT_BIT_FAMILY: &str = "CozetteVector";

impl Look {
    /// The look of the theme on screen, for code that reads the saved preferences itself.
    pub(in crate::ui) fn active() -> Option<Self> {
        ACTIVE.get()
    }

    pub(super) fn set_active(look: Option<Self>) {
        ACTIVE.set(look);
    }

    pub(in crate::ui) fn font_family(self) -> Option<&'static str> {
        match self {
            Self::Pixel => None,
            Self::EightBit => Some(EIGHT_BIT_FAMILY),
        }
    }

    /// The text size this look draws at for a saved size, desktop text scaling included.
    pub(in crate::ui) fn text_px(self, saved: TextSize) -> Option<f64> {
        match self {
            Self::Pixel => None,
            Self::EightBit => {
                let wanted = f64::from(saved.root_font_px()) * desktop_text_scale_factor();
                Some(if wanted >= EIGHT_BIT_DOUBLE_FROM_PX {
                    EIGHT_BIT_PX * 2.0
                } else {
                    EIGHT_BIT_PX
                })
            }
        }
    }
}

/// Saves a text size picked in a window. A theme with its own text size ignores it, so
/// the size the user chose for other themes is not changed unseen.
pub(in crate::ui) fn save_picked_text_size(size: TextSize) -> bool {
    if Look::active() == Some(Look::EightBit) {
        return false;
    }
    PreferenceManager::shared().set_text_size(size);
    true
}

impl ThemeManager {
    /// The look of the theme that supplies the colors. Desktop and Omarchy palettes and
    /// the user's own theme files have none; a live preview keeps the selected theme's.
    pub(super) fn theme_look(&self) -> Option<ThemeLook> {
        if self.follows_omarchy()
            || (self.follows_desktop_theme() && self.desktop_tokens().is_some())
        {
            return None;
        }
        let id = self.effective_theme_id();
        self.themes
            .borrow()
            .iter()
            .find(|theme| theme.id == id)
            .and_then(|theme| theme.look.clone())
    }
}

#[cfg(test)]
mod tests;
