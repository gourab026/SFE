// SPDX-License-Identifier: MIT

use super::*;
use crate::ui::theme::azure_tokens;

#[test]
fn readability_names_each_pair_below_its_floor() {
    let readable = azure_tokens();
    assert!(readability_issues(&readable).is_empty());
    for (text, dim_text, surface, failing) in [
        (
            "#777777",
            None,
            None,
            vec![ReadabilityCheck::TextOnBackground],
        ),
        (
            "#ffffff",
            Some("#3a3a3a"),
            None,
            vec![
                ReadabilityCheck::DimTextOnBackground,
                ReadabilityCheck::DimTextOnSurface,
            ],
        ),
        (
            "#ffffff",
            None,
            Some("#f0f0f0"),
            vec![
                ReadabilityCheck::TextOnSurface,
                ReadabilityCheck::DimTextOnSurface,
            ],
        ),
    ] {
        let mut tokens = readable.clone();
        tokens.background = "#202020".to_owned();
        tokens.surface = surface.unwrap_or("#202020").to_owned();
        tokens.text = text.to_owned();
        tokens.dim_text = dim_text.unwrap_or("#cccccc").to_owned();
        let found: Vec<_> = readability_issues(&tokens)
            .into_iter()
            .map(|(check, _)| check)
            .collect();
        assert_eq!(found, failing, "text {text}");
    }
    let mut broken = readable;
    broken.text = "not a color".to_owned();
    assert!(readability_issues(&broken).is_empty());
}
