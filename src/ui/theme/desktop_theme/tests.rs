// SPDX-License-Identifier: MIT

use super::*;

const NIGHTFOX: &str = "
/* @define-color theme_bg_color #ff0000; is a comment */
@define-color theme_fg_color #f6f2ee;
@define-color theme_text_color @theme_fg_color;
@define-color theme_bg_color #192330;
@define-color theme_base_color #212e3f;
@define-color theme_selected_bg_color #719cd6;
@define-color borders rgba(246, 242, 238, 0.12);
@define-color error_color #a5222f;
@define-color wm_title shade(#eeeeec, 1.8);
window { background-color: @theme_bg_color; }
";

#[test]
fn named_colors_follow_references_alpha_and_mix_and_skip_comments() {
    let colors = named_colors(&format!(
        "{NIGHTFOX}@define-color faded alpha(@theme_fg_color, 0.5);\
         @define-color halfway mix(#000000, #ffffff, 0.5);"
    ));
    let rgba = |name: &str| resolve(&colors, &format!("@{name}")).map(hex);
    assert_eq!(rgba("theme_bg_color").as_deref(), Some("#192330"));
    assert_eq!(rgba("theme_text_color").as_deref(), Some("#f6f2ee"));
    assert_eq!(rgba("halfway").as_deref(), Some("#808080"));
    let faded = resolve(&colors, "@faded").expect("alpha() resolves");
    assert!((faded.alpha() - 0.5).abs() < 0.01);
    assert_eq!(rgba("wm_title"), None, "shade() is not evaluated");
    assert_eq!(rgba("missing"), None);
}

#[test]
fn reference_cycles_resolve_to_nothing() {
    let colors = named_colors("@define-color a @b; @define-color b @a;");
    assert_eq!(resolve(&colors, "@a"), None);
}

#[test]
fn a_gtk_theme_maps_onto_readable_tokens() {
    let tokens = tokens_from_stylesheet("Nightfox-Dark", NIGHTFOX).expect("tokens");
    assert_eq!(tokens.name, "Nightfox-Dark");
    assert_eq!(tokens.background, "#212e3f");
    assert_eq!(tokens.surface, "#192330");
    assert_eq!(tokens.accent, "#719cd6");
    assert_ne!(
        tokens.border, tokens.surface,
        "translucent borders stay visible"
    );
    for (foreground, floor) in [(&tokens.text, 4.5), (&tokens.dim_text, 4.5)] {
        assert!(
            omarchy::contrast(foreground, &tokens.background) >= floor,
            "{foreground} on {}",
            tokens.background
        );
    }
    assert!(omarchy::contrast(&tokens.accent, &tokens.background) >= 3.0);
}

#[test]
fn a_stylesheet_without_window_or_text_colors_has_no_tokens() {
    assert!(tokens_from_stylesheet("Broken", "@define-color theme_bg_color #000;").is_none());
    assert!(tokens_from_stylesheet("Empty", "window { color: red; }").is_none());
}

#[test]
fn built_in_and_unknown_themes() {
    let light = tokens_for(Some("Default"), false, Some("green")).expect("built-in theme");
    let dark = tokens_for(Some("Adwaita"), true, None).expect("built-in dark theme");
    assert_eq!(light.name, "Adwaita");
    assert_eq!(light.accent, "#3a944a");
    assert!(omarchy::is_light(&light.background, None));
    assert!(!omarchy::is_light(&dark.background, None));
    assert!(tokens_for(Some("High Contrast"), false, None).is_none());
    assert!(tokens_for(Some("SFE-No-Such-Theme"), false, None).is_none());
    assert!(tokens_for(Some("../etc"), false, None).is_none());
}

#[test]
fn local_imports_are_followed_and_resource_imports_are_not() {
    let cases = [
        (r#"@import url("colors.css");"#, Some("colors.css")),
        ("@import url('dark/colors.css')", Some("dark/colors.css")),
        (
            r#"@import url("file:///usr/share/themes/x/gtk.css");"#,
            Some("/usr/share/themes/x/gtk.css"),
        ),
        (r#"@import url("resource:///org/theme/gtk.css");"#, None),
        ("window { color: red; }", None),
    ];
    for (line, expected) in cases {
        assert_eq!(import_target(line), expected.map(PathBuf::from), "{line}");
    }
}
