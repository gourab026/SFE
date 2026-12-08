// SPDX-License-Identifier: MIT

use super::super::*;

#[test]
fn custom_text_size_shortcuts_accept_standard_and_keypad_keys_without_stealing_alt_combinations() {
    use gtk::gdk::{Key, ModifierType as M};
    let size = TextSize::new(24);
    let shortcut = |key, modifiers| {
        size.for_shortcut(
            &crate::ui::keys::KeyPress::from_signal(key, 0, modifiers),
            TextSize::default(),
        )
    };
    for key in [Key::plus, Key::equal] {
        assert_eq!(shortcut(key, M::CONTROL_MASK), Some(TextSize::new(25)));
        assert_eq!(
            shortcut(key, M::CONTROL_MASK | M::SHIFT_MASK),
            Some(TextSize::new(25))
        );
    }
    assert_eq!(
        shortcut(Key::KP_Add, M::CONTROL_MASK),
        Some(TextSize::new(25))
    );
    // Shift types nothing else on the keypad, so it is part of the shortcut there.
    assert_eq!(shortcut(Key::KP_Add, M::CONTROL_MASK | M::SHIFT_MASK), None);
    for key in [Key::minus, Key::KP_Subtract] {
        assert_eq!(shortcut(key, M::CONTROL_MASK), Some(TextSize::new(23)));
    }
    for key in [Key::_0, Key::KP_0] {
        assert_eq!(shortcut(key, M::CONTROL_MASK), Some(TextSize::default()));
    }
    assert_eq!(
        shortcut(Key::parenright, M::CONTROL_MASK | M::SHIFT_MASK),
        None
    );
    for modifiers in [
        M::empty(),
        M::SHIFT_MASK,
        M::CONTROL_MASK | M::ALT_MASK,
        M::CONTROL_MASK | M::SUPER_MASK,
    ] {
        assert_eq!(shortcut(Key::plus, modifiers), None);
    }
}

#[test]
fn root_font_size_snaps_to_a_whole_effective_pixel() {
    let scale_factor = 13.0 / 11.0;
    let root_font_px = snapped_root_font_px(15, scale_factor);

    assert_eq!(root_font_px, 18.0);
}

#[test]
fn root_font_size_is_unchanged_without_desktop_scaling() {
    let size = TextSize::new(15);
    assert_eq!(
        snapped_root_font_px(size.root_font_px(), 1.0),
        f64::from(size.root_font_px())
    );
}

#[test]
fn invalid_scaling_values_leave_the_root_font_size_unchanged() {
    for scale_factor in [0.0, -1.0, f64::NAN] {
        assert_eq!(snapped_root_font_px(15, scale_factor), 15.0);
    }
}

#[test]
fn xft_dpi_converts_to_desktop_text_scale() {
    assert_eq!(text_scale_factor_from_xft_dpi(-1), 1.0);
    assert_eq!(text_scale_factor_from_xft_dpi(96 * 1024), 1.0);
    assert!((text_scale_factor_from_xft_dpi(115_200) - 1.171_875).abs() < f64::EPSILON);
}

#[test]
fn desktop_font_names_convert_to_logical_pixels() {
    use super::super::desktop_scale::text_size_from_font_name as size;
    assert_eq!(size("JetBrainsMono Nerd Font 11"), Some(TextSize::new(15)));
    assert_eq!(size("Sans 10"), Some(TextSize::new(13)));
    assert_eq!(size("Inter 14px"), Some(TextSize::new(14)));
    assert_eq!(size("Sans"), None);
}

#[test]
fn the_old_fixed_default_reads_as_following_the_desktop() {
    let chosen = |text: &str| {
        let mut preferences =
            super::super::persistence::parse_preferences(text).expect("settings parse");
        preferences.normalize_loaded();
        preferences.text_size
    };
    assert_eq!(chosen("text_size = 13\n"), None);
    assert_eq!(chosen("text_size = 14\n"), Some(TextSize::new(14)));
    assert_eq!(chosen(""), None);
    assert_eq!(
        chosen("text_size = 14\ninterface_text_size = 16\n"),
        Some(TextSize::new(16))
    );
}

#[test]
fn a_chosen_13_px_survives_a_save_and_reload() {
    let preferences = Preferences {
        text_size: Some(TextSize::new(13)),
        ..Preferences::default()
    };
    let saved = toml::to_string(&preferences).expect("settings serialize");
    assert!(!saved.contains("\ntext_size"));
    let mut loaded = super::super::persistence::parse_preferences(&saved).expect("settings parse");
    loaded.normalize_loaded();
    assert_eq!(loaded.text_size, Some(TextSize::new(13)));
}
