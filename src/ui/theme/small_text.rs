// SPDX-License-Identifier: MIT

//! A readable minimum for the default face's small labels. `style.css` sizes text in
//! `em`, and Source Sans 3 is small enough that the lower steps are hard to read.

/// Smallest text of the default face at the default text size or above.
const SMALLEST_PX: f64 = 12.0;
/// The drawn root size at the default text size; smaller preferences lower the minimum.
const DEFAULT_TEXT_PX: f64 = 14.0;

/// The `font-size` of every rule in `stylesheet`, repeated in order so the cascade is
/// unchanged, with sizes under the minimum raised to it.
pub(super) fn css(stylesheet: &str, text_px: f64) -> String {
    let floor = SMALLEST_PX * (text_px / DEFAULT_TEXT_PX).min(1.0);
    without_comments(stylesheet)
        .split('}')
        .filter_map(|rule| {
            let (selector, declarations) = rule.rsplit_once('{')?;
            let size = declarations
                .split(';')
                .find_map(|declaration| declaration.trim().strip_prefix("font-size:"))?;
            let size = raised(size.trim(), text_px, floor)?;
            Some(format!("{} {{ font-size: {size}; }}\n", selector.trim()))
        })
        .collect()
}

/// `None` leaves the rule alone: a pixel size that is already large enough.
fn raised(size: &str, text_px: f64, floor: f64) -> Option<String> {
    let number = |unit| size.strip_suffix(unit)?.parse::<f64>().ok();
    let minimum = || format!("{floor:.3}px");
    if let Some(px) = number("px") {
        return (px < floor).then(minimum);
    }
    match number("em") {
        Some(em) if em * text_px < floor => Some(minimum()),
        _ => Some(size.to_owned()),
    }
}

fn without_comments(stylesheet: &str) -> String {
    let mut parts = stylesheet.split("/*");
    let first = parts.next().unwrap_or_default().to_owned();
    parts.fold(first, |mut kept, part| {
        kept.push_str(part.split_once("*/").map_or("", |(_, rest)| rest));
        kept
    })
}

#[cfg(test)]
mod tests;
