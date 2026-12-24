// SPDX-License-Identifier: MIT

use super::*;
use crate::ui::theme::library::builtins;

fn color<'a>(colors: &'a [(&'static str, String); 11], name: &str) -> &'a str {
    colors
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, color)| color.as_str())
        .expect("a known colour")
}

#[test]
fn scan_colors_are_readable_in_every_theme() {
    let themes = builtins();
    assert!(themes.len() > 100, "every bundled theme is checked");
    for theme in themes {
        let tokens = &theme.tokens;
        let colors = colors(tokens);
        let pages = [tokens.background.as_str(), tokens.surface.as_str()];
        let rows = [pages[0], pages[1], color(&colors, "selected")];
        let wanted: [(&str, &[&str], f64); 9] = [
            ("text", &rows, 4.5),
            ("dim", &rows, 4.5),
            ("link", &pages, 4.5),
            ("critical", &rows, 3.0),
            ("high", &rows, 3.0),
            ("medium", &rows, 3.0),
            ("low", &rows, 3.0),
            ("accent", &rows, 3.0),
            ("ok", &pages, 3.0),
        ];
        for (name, backgrounds, ratio) in wanted {
            for background in backgrounds {
                let found = contrast(color(&colors, name), background).expect("a colour");
                assert!(
                    found >= ratio,
                    "{name} on {background} in {}: {found:.2}",
                    tokens.name
                );
            }
        }
    }
}

#[test]
fn a_danger_color_like_another_severity_is_replaced() {
    let theme = builtins().swap_remove(0);
    let orange = ThemeTokens {
        danger: ON_DARK.orange.to_owned(),
        background: "#101418".to_owned(),
        surface: "#181c20".to_owned(),
        text: "#e6e6e6".to_owned(),
        selection: None,
        ..theme.tokens
    };
    let colors = colors(&orange);
    assert!(distance(color(&colors, "critical"), color(&colors, "high")) >= APART);
}
