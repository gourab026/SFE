// SPDX-License-Identifier: MIT

//! Colours of the security scan. A theme names only its danger colour, and many themes'
//! own colours are too faint for small text, so each is moved toward black or white
//! until it can be read.

use super::{
    ThemeTokens, blend,
    generated_css::{contrast, is_light},
    omarchy::toward,
    parse_rgb_channels,
};

const TEXT: f64 = 4.5;
const MARK: f64 = 3.0;
const LINE: f64 = 1.6;
/// In light themes orange is too close to yellow at the usual contrast.
const MARK_ON_LIGHT: f64 = 4.0;
/// Distances in the OKLab colour space, times 100.
const APART: f64 = 10.0;
const FAR_APART: f64 = 15.0;
const OTHER_REDS: [&str; 3] = ["#e5484d", "#c81e2b", "#ff5c7a"];

struct Hues {
    orange: &'static str,
    yellow: &'static str,
    green: &'static str,
}

const ON_DARK: Hues = Hues {
    orange: "#f99157",
    yellow: "#ffcc66",
    green: "#99cc99",
};
const ON_LIGHT: Hues = Hues {
    orange: "#f5871f",
    yellow: "#c99e00",
    green: "#718c00",
};

pub(super) fn css(tokens: &ThemeTokens) -> String {
    colors(tokens)
        .iter()
        .map(|(name, color)| format!("@define-color strata_scan_{name} {color};\n"))
        .collect()
}

fn colors(tokens: &ThemeTokens) -> [(&'static str, String); 11] {
    let light = is_light(tokens);
    let hues = if light { ON_LIGHT } else { ON_DARK };
    let selected = tokens
        .selection
        .clone()
        .filter(|color| parse_rgb_channels(color).is_some())
        .unwrap_or_else(|| blend(&tokens.background, &tokens.accent, 0.22));
    let pages = [tokens.background.as_str(), tokens.surface.as_str()];
    let rows = [pages[0], pages[1], selected.as_str()];
    let high = lift(hues.orange, &rows, if light { MARK_ON_LIGHT } else { MARK });
    let medium = lift(hues.yellow, &rows, MARK);
    let low = lift(&tokens.dim_text, &rows, MARK);
    let critical = critical(&tokens.danger, &rows, [&high, &medium, &low]);
    [
        ("critical", critical),
        ("high", high),
        ("medium", medium),
        ("low", low),
        ("ok", lift(hues.green, &pages, MARK)),
        ("text", lift(&tokens.text, &rows, TEXT)),
        ("dim", lift(&tokens.dim_text, &rows, TEXT)),
        ("link", lift(&tokens.accent, &pages, TEXT)),
        ("accent", lift(&tokens.accent, &rows, MARK)),
        ("border", lift(&tokens.border, &pages, LINE)),
        ("selected", selected),
    ]
}

/// The theme's own danger colour, unless it could be mistaken for another severity.
fn critical(danger: &str, backgrounds: &[&str], others: [&str; 3]) -> String {
    let nearest = |color: &str| {
        others
            .iter()
            .map(|other| distance(color, other))
            .fold(f64::MAX, f64::min)
    };
    let own = lift(danger, backgrounds, MARK);
    let mut best = (nearest(&own), own);
    if best.0 >= APART {
        return best.1;
    }
    for red in OTHER_REDS {
        let red = lift(red, backgrounds, MARK);
        let distance = nearest(&red).min(FAR_APART);
        if distance > best.0 {
            best = (distance, red);
        }
    }
    best.1
}

/// Moves `color` toward black or white, but only as far as `ratio` needs.
fn lift(color: &str, backgrounds: &[&str], ratio: f64) -> String {
    let lowest = |color: &str| {
        backgrounds
            .iter()
            .filter_map(|background| contrast(color, background))
            .fold(f64::MAX, f64::min)
    };
    let pole = if lowest("#000000") >= lowest("#ffffff") {
        "#000000"
    } else {
        "#ffffff"
    };
    toward(color, pole, |color| lowest(color) >= ratio)
}

fn distance(left: &str, right: &str) -> f64 {
    let (Some(left), Some(right)) = (oklab(left), oklab(right)) else {
        return 0.0;
    };
    let squares = left
        .iter()
        .zip(right)
        .map(|(left, right)| (left - right).powi(2));
    100.0 * squares.sum::<f64>().sqrt()
}

fn oklab(color: &str) -> Option<[f64; 3]> {
    let [red, green, blue] = parse_rgb_channels(color)?.map(|channel| {
        let value = f64::from(channel) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    });
    let mix =
        |weights: [f64; 3]| (weights[0] * red + weights[1] * green + weights[2] * blue).cbrt();
    let long = mix([0.412_221_470_8, 0.536_332_536_3, 0.051_445_992_9]);
    let middle = mix([0.211_903_498_2, 0.680_699_545_1, 0.107_396_956_6]);
    let short = mix([0.088_302_461_9, 0.281_718_837_6, 0.629_978_700_5]);
    Some([
        0.210_454_255_3 * long + 0.793_617_785 * middle - 0.004_072_046_8 * short,
        1.977_998_495_1 * long - 2.428_592_205 * middle + 0.450_593_709_9 * short,
        0.025_904_037_1 * long + 0.782_771_766_2 * middle - 0.808_675_766 * short,
    ])
}

#[cfg(test)]
mod tests;
