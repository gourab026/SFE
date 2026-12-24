// SPDX-License-Identifier: MIT

//! Settings that a pixel theme decides for itself. While one is on, their rows show what
//! it draws and the saved choice in words, instead of a control that would do nothing.

use gtk::prelude::*;

use crate::{
    services::icon_packs,
    ui::{
        preferences::{FileIconColors, PreferenceManager},
        theme::{EIGHT_BIT_FAMILY, Look, ThemeManager},
    },
};

#[derive(Clone, Copy)]
pub(super) enum Setting {
    Font,
    TextSize,
    Corners,
    IconPack,
    FileIconColors,
    Glow,
}

/// What a locked row says.
#[derive(Clone, PartialEq)]
struct Lock {
    value: String,
    note: String,
}

impl Setting {
    /// What the theme uses in place of the user's choice, or `None` if it follows it.
    fn drawn(self, look: Look, preferences: &PreferenceManager) -> Option<String> {
        match self {
            Self::Font => look.font_family().map(str::to_owned),
            Self::TextSize => look
                .text_px(preferences.text_size())
                .map(|size| size.to_string()),
            Self::Corners => Some("0".to_owned()),
            Self::IconPack => Some("Pixelarticons".to_owned()),
            Self::FileIconColors => Some(crate::i18n::tr("Theme colors")),
            Self::Glow => Some(crate::i18n::tr("Off")),
        }
    }

    fn saved(self, preferences: &PreferenceManager) -> String {
        match self {
            Self::Font => preferences
                .interface_font()
                .unwrap_or_else(|| crate::i18n::tr("Default")),
            Self::TextSize => preferences.text_size().root_font_px().to_string(),
            Self::Corners => preferences.corner_roundness().percent().to_string(),
            Self::IconPack => preferences
                .interface_icon_pack()
                .and_then(|id| icon_packs::pack(&id))
                .map_or("Lucide", |pack| pack.name.as_str())
                .to_owned(),
            Self::FileIconColors => crate::i18n::tr(match preferences.file_icon_colors() {
                FileIconColors::Brand => "Brand colors",
                FileIconColors::Theme => "Theme colors",
            }),
            Self::Glow => crate::i18n::tr(if preferences.element_glow() {
                "On"
            } else {
                "Off"
            }),
        }
    }

    /// The setting whose row in Settings has this search id.
    fn with_id(id: &str) -> Option<Self> {
        Some(match id {
            "interface-font" => Self::Font,
            "text" => Self::TextSize,
            "roundness" => Self::Corners,
            "icon-packs" => Self::IconPack,
            "file-icon-colors" => Self::FileIconColors,
            "glow" => Self::Glow,
            _ => return None,
        })
    }

    fn lock(self, themes: &ThemeManager) -> Option<Lock> {
        let preferences = PreferenceManager::shared();
        let value = self.drawn(Look::active()?, &preferences)?;
        let note = rust_i18n::t!(
            "Set by %{theme}. Your choice, %{value}, comes back with any other theme.",
            theme = themes.appearance_tokens().name,
            value = self.saved(&preferences)
        )
        .into_owned();
        Some(Lock { value, note })
    }
}

/// Whether the theme decides the setting with this search id.
pub(in crate::ui::settings) fn is_locked(id: &str) -> bool {
    Setting::with_id(id).is_some_and(|setting| setting.lock(&ThemeManager::shared()).is_some())
}

/// Replaces the description and the control of a settings row while its setting is
/// locked. The control keeps showing the saved choice and is never written to.
pub(super) fn lock_row(row: &gtk::Box, setting: Setting) {
    let Some(copy) = row.first_child().and_downcast::<gtk::Box>() else {
        return;
    };
    let title = copy.first_child();
    let mut replaced = Vec::new();
    let mut description = title.as_ref().and_then(gtk::Widget::next_sibling);
    while let Some(widget) = description {
        description = widget.next_sibling();
        replaced.push(widget.downgrade());
    }
    let control = row.last_child().filter(|control| control != &copy);
    replaced.extend(control.map(|control| control.downgrade()));
    let note = gtk::Label::builder()
        .xalign(0.0)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .visible(false)
        .build();
    note.add_css_class("settings-option-description");
    copy.insert_child_after(&note, title.as_ref());
    let value = gtk::Label::builder()
        .valign(gtk::Align::Center)
        .visible(false)
        .build();
    value.add_css_class("settings-value-locked");
    // Other code finds the control as the last child of its row.
    row.insert_child_after(&value, Some(&copy));
    let note = note.downgrade();
    ThemeManager::shared().bind_theme_preference(
        &value,
        move |themes| setting.lock(themes),
        move |value, lock| {
            let (Some(note), Some(value)) = (note.upgrade(), value.downcast_ref::<gtk::Label>())
            else {
                return;
            };
            for widget in replaced.iter().filter_map(gtk::glib::WeakRef::upgrade) {
                widget.set_visible(lock.is_none());
            }
            note.set_visible(lock.is_some());
            value.set_visible(lock.is_some());
            if let Some(lock) = lock {
                note.set_text(&lock.note);
                value.set_text(&lock.value);
            }
        },
    );
}

/// Calls `apply` with whether `setting` is locked, now and whenever that changes.
pub(super) fn follow_lock(
    widget: &impl IsA<gtk::Widget>,
    setting: Setting,
    apply: impl Fn(&gtk::Widget, bool) + 'static,
) {
    ThemeManager::shared().bind_theme_preference(
        widget,
        move |themes| setting.lock(themes).is_some(),
        apply,
    );
}

/// Font names for the Interface font list. The bundled pixel font belongs to the 8-bit
/// themes; elsewhere it counts only once the user downloaded or chose it.
pub(super) fn offers_family(family: &str, preferences: &PreferenceManager) -> bool {
    use crate::services::{font_catalog, user_fonts};
    family != EIGHT_BIT_FAMILY
        || preferences.interface_font().as_deref() == Some(family)
        || font_catalog::catalog()
            .iter()
            .filter(|font| font.family == family)
            .any(|font| {
                let directory = font_catalog::directory(&user_fonts::directory());
                font_catalog::is_installed(font, &directory)
            })
}

#[cfg(test)]
mod tests;
