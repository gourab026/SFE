// SPDX-License-Identifier: MIT

use gtk::prelude::*;

/// The bundled interface font; the Nerd Font build covers icon glyphs it lacks.
pub(super) const DEFAULT_FAMILIES: [&str; 2] = ["JetBrains Mono", "JetBrainsMono Nerd Font"];

/// The chosen family first, then the bundled ones, so text keeps the default
/// look when a saved family is no longer installed.
fn families(custom: Option<&str>) -> Vec<&str> {
    custom
        .into_iter()
        .chain(DEFAULT_FAMILIES)
        .filter(|family| !family.is_empty())
        .collect()
}

/// Interface text rules. GTK's built-in theme resets popover fonts with
/// `font: initial`, so popovers and their children restate the family.
pub(super) fn stylesheet(custom: Option<&str>) -> String {
    let stack = families(custom)
        .into_iter()
        .map(css_string)
        .chain(["monospace".to_owned()])
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "*, popover.background, popover.background > contents, popover.background label, popover.background button {{ font-family: {stack}; }}\n"
    )
}

/// Whether the interface face is monospace. The bundled default is; a chosen family
/// is looked up among installed fonts, and one no longer installed falls back to the
/// default.
pub(super) fn is_monospace(custom: Option<&str>) -> bool {
    let Some(name) = custom.filter(|name| !name.is_empty()) else {
        return true;
    };
    gtk::Label::new(None)
        .pango_context()
        .list_families()
        .iter()
        .find(|family| family.name().eq_ignore_ascii_case(name))
        .is_none_or(|family| family.is_monospace())
}

/// The `gtk-font-name` value for widgets that read the setting instead of CSS.
pub(super) fn font_name(custom: Option<&str>, root_font_px: f64) -> String {
    let mut description = gtk::pango::FontDescription::new();
    description.set_family(&families(custom).join(","));
    description.set_absolute_size(root_font_px * f64::from(gtk::pango::SCALE));
    description.to_str().into()
}

fn css_string(value: &str) -> String {
    let mut quoted = String::with_capacity(value.len() + 2);
    quoted.push('"');
    for character in value.chars() {
        match character {
            '"' | '\\' => {
                quoted.push('\\');
                quoted.push(character);
            }
            '\n' | '\r' | '\u{c}' => quoted.push(' '),
            _ => quoted.push(character),
        }
    }
    quoted.push('"');
    quoted
}

#[cfg(test)]
mod tests;
