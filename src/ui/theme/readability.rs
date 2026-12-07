// SPDX-License-Identifier: MIT

//! The contrast each text color needs on the backgrounds it sits on.

use super::{ThemeTokens, library::validate_tokens, omarchy::contrast};

type Color = fn(&ThemeTokens) -> &str;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReadabilityCheck {
    TextOnBackground,
    TextOnSurface,
    DimTextOnBackground,
    DimTextOnSurface,
}

impl ReadabilityCheck {
    pub(crate) const ALL: [Self; 4] = [
        Self::TextOnBackground,
        Self::TextOnSurface,
        Self::DimTextOnBackground,
        Self::DimTextOnSurface,
    ];

    fn colors(self) -> (Color, Color) {
        let text: Color = |tokens| &tokens.text;
        let dim: Color = |tokens| &tokens.dim_text;
        let background: Color = |tokens| &tokens.background;
        let surface: Color = |tokens| &tokens.surface;
        match self {
            Self::TextOnBackground => (text, background),
            Self::TextOnSurface => (text, surface),
            Self::DimTextOnBackground => (dim, background),
            Self::DimTextOnSurface => (dim, surface),
        }
    }

    /// Body text on the window background meets WCAG AA; panels carry shorter labels.
    pub(crate) fn floor(self) -> f64 {
        match self {
            Self::TextOnBackground | Self::DimTextOnBackground => 4.5,
            Self::TextOnSurface | Self::DimTextOnSurface => 3.0,
        }
    }

    pub(crate) fn ratio(self, tokens: &ThemeTokens) -> f64 {
        let (color, background) = self.colors();
        contrast(color(tokens), background(tokens))
    }

    pub(crate) fn message(self, ratio: f64) -> String {
        let ratio = format!("{ratio:.1}");
        let floor = format!("{}", self.floor());
        match self {
            Self::TextOnBackground => rust_i18n::t!(
                "Text is hard to read on the background (%{ratio}:1; needs %{floor}:1).",
                ratio = ratio,
                floor = floor
            ),
            Self::TextOnSurface => rust_i18n::t!(
                "Text is hard to read on panels (%{ratio}:1; needs %{floor}:1).",
                ratio = ratio,
                floor = floor
            ),
            Self::DimTextOnBackground => rust_i18n::t!(
                "Dim text is hard to read on the background (%{ratio}:1; needs %{floor}:1).",
                ratio = ratio,
                floor = floor
            ),
            Self::DimTextOnSurface => rust_i18n::t!(
                "Dim text is hard to read on panels (%{ratio}:1; needs %{floor}:1).",
                ratio = ratio,
                floor = floor
            ),
        }
        .into_owned()
    }
}

/// The checks `tokens` fails with the ratio each reached; none for colors that do not
/// validate, which the save path reports instead.
pub(crate) fn readability_issues(tokens: &ThemeTokens) -> Vec<(ReadabilityCheck, f64)> {
    if validate_tokens(tokens).is_err() {
        return Vec::new();
    }
    ReadabilityCheck::ALL
        .into_iter()
        .map(|check| (check, check.ratio(tokens)))
        .filter(|(check, ratio)| *ratio < check.floor())
        .collect()
}

#[cfg(test)]
mod tests;
