// SPDX-License-Identifier: MIT

use std::cell::Cell;

use gtk::prelude::*;

const INTERFACE_FAMILY: &str = "Source Sans 3";
const CODE_FAMILY: &str = "Source Code Pro";
/// Bundled monospace families. The Nerd Font build covers icon glyphs the others lack.
const JETBRAINS_FAMILIES: [&str; 2] = ["JetBrains Mono", "JetBrainsMono Nerd Font"];

/// Source Sans 3 has a smaller x-height than the monospace faces the interface
/// sizes were chosen for, so its text is drawn this much larger.
const DEFAULT_FACE_SCALE: f64 = 1.08;

/// Everything that shows code, commands, hashes or other data read character by character.
const CODE_SELECTORS: [&str; 7] = [
    ".monospace",
    ".monospace text",
    ".preview-text",
    ".preview-text text",
    ".preview-source-lines",
    "entry.preview-command-entry",
    "entry.preview-command-entry text",
];

/// Code labels that a JetBrains Mono choice leaves in the desktop's monospace face.
const LOG_SELECTORS: [&str; 3] = [".custom-css-preview", ".diagnostics-detail", ".job-log"];

thread_local! {
    static CODE_SPAN_FAMILY: Cell<&'static str> = const { Cell::new(Face::Default.code_span_family()) };
}

/// The kind of face the interface is drawn in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Face {
    /// Source Sans 3, chosen or because nothing else usable is.
    Default,
    /// JetBrains Mono chosen by the user; code follows it.
    JetBrains,
    /// Any other installed family.
    Other { monospace: bool },
}

impl Face {
    /// A family that is no longer installed counts as the default.
    pub(super) fn of(custom: Option<&str>) -> Self {
        let Some(name) = custom.filter(|name| !name.is_empty()) else {
            return Self::Default;
        };
        if name.eq_ignore_ascii_case(INTERFACE_FAMILY) {
            return Self::Default;
        }
        if JETBRAINS_FAMILIES
            .iter()
            .any(|family| family.eq_ignore_ascii_case(name))
        {
            return Self::JetBrains;
        }
        gtk::Label::new(None)
            .pango_context()
            .list_families()
            .iter()
            .find(|family| family.name().eq_ignore_ascii_case(name))
            .map_or(Self::Default, |family| Self::Other {
                monospace: family.is_monospace(),
            })
    }

    pub(super) fn is_monospace(self) -> bool {
        matches!(self, Self::JetBrains | Self::Other { monospace: true })
    }

    /// How much larger than the text-size preference this face draws text.
    pub(super) fn text_scale(self) -> f64 {
        match self {
            Self::Default => DEFAULT_FACE_SCALE,
            Self::JetBrains | Self::Other { .. } => 1.0,
        }
    }

    fn code_families(self) -> Vec<&'static str> {
        let lead = (self != Self::JetBrains).then_some(CODE_FAMILY);
        lead.into_iter().chain(JETBRAINS_FAMILIES).collect()
    }

    /// The Pango family list for code inside document text.
    const fn code_span_family(self) -> &'static str {
        match self {
            Self::JetBrains => "monospace",
            Self::Default | Self::Other { .. } => "Source Code Pro,JetBrains Mono,monospace",
        }
    }
}

/// The chosen family first, then the bundled ones, so text keeps the default
/// look when a saved family is no longer installed.
fn families(custom: Option<&str>, face: Face) -> Vec<&str> {
    let interface = (face != Face::JetBrains).then_some(INTERFACE_FAMILY);
    custom
        .into_iter()
        .chain(interface)
        .chain(JETBRAINS_FAMILIES)
        .filter(|family| !family.is_empty())
        .collect()
}

fn css_stack(families: Vec<&str>, generic: &str) -> String {
    families
        .into_iter()
        .map(css_string)
        .chain([generic.to_owned()])
        .collect::<Vec<_>>()
        .join(", ")
}

/// Interface and code text rules. GTK's built-in theme resets popover fonts with
/// `font: initial`, so popovers and their children restate the family.
pub(super) fn stylesheet(custom: Option<&str>) -> String {
    let face = Face::of(custom);
    let generic = if face == Face::JetBrains {
        "monospace"
    } else {
        "sans-serif"
    };
    let interface = css_stack(families(custom, face), generic);
    let code = css_stack(face.code_families(), "monospace");
    let logs = if face == Face::JetBrains {
        "monospace"
    } else {
        &code
    };
    let code_rule = font_rule(&CODE_SELECTORS, &code);
    let log_rule = font_rule(&LOG_SELECTORS, logs);
    format!(
        "*, popover.background, popover.background > contents, popover.background label, popover.background button {{ font-family: {interface}; }}\n{code_rule}{log_rule}"
    )
}

/// One rule for `selectors`, inside popovers too.
fn font_rule(selectors: &[&str], stack: &str) -> String {
    let selectors = selectors
        .iter()
        .flat_map(|selector| {
            [
                (*selector).to_owned(),
                format!("popover.background {selector}"),
            ]
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!("{selectors} {{ font-family: {stack}; }}\n")
}

/// Remembers which family code spans in rendered documents use.
pub(super) fn set_code_span_face(face: Face) {
    CODE_SPAN_FAMILY.set(face.code_span_family());
}

/// For a look with one face for everything, code included.
pub(super) fn set_code_span_family(family: &'static str) {
    CODE_SPAN_FAMILY.set(family);
}

pub(super) fn code_span_family() -> &'static str {
    CODE_SPAN_FAMILY.get()
}

/// The `gtk-font-name` value for widgets that read the setting instead of CSS.
pub(super) fn font_name(custom: Option<&str>, text_px: f64) -> String {
    let mut description = gtk::pango::FontDescription::new();
    description.set_family(&families(custom, Face::of(custom)).join(","));
    description.set_absolute_size(text_px * f64::from(gtk::pango::SCALE));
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
