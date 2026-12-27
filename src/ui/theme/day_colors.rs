// SPDX-License-Identifier: MIT

//! Colours for the days of an activity calendar, from a quiet day to a busy one, and
//! the colour of a text on each.

use super::{ThemeTokens, blend, generated_css::text_on};

/// How much of the accent each level with work has.
const SHARES: [f64; 4] = [0.22, 0.44, 0.7, 1.0];
const QUIET: f64 = 0.07;

pub(super) fn css(tokens: &ThemeTokens) -> String {
    (0..)
        .zip(fills(tokens))
        .map(|(level, fill)| {
            let text = text_on(&fill, tokens);
            format!(
                "@define-color strata_day_{level} {fill};\n@define-color strata_on_day_{level} {text};\n"
            )
        })
        .collect()
}

fn fills(tokens: &ThemeTokens) -> [String; 5] {
    let work = SHARES.map(|share| blend(&tokens.surface, &tokens.accent, share));
    let [low, some, much, most] = work;
    let quiet = blend(&tokens.surface, &tokens.text, QUIET);
    [quiet, low, some, much, most]
}

#[cfg(test)]
mod tests;
