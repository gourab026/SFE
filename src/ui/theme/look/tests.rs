// SPDX-License-Identifier: MIT

use gtk::{gdk, prelude::*};

use super::Look;
use crate::{
    assets::{icons, pixel::PixelIcon, primary_icon, set_custom_colored_icon},
    test_support::{gtk_test, gtk_test_with_env, present_window},
    ui::{
        preferences::{PreferenceManager, TextSize, config_directory},
        theme::{
            ThemeManager,
            library::themes_directory,
            system_appearance::{GNOME_COLOR_SCHEME_KEY, gnome_interface_settings},
        },
    },
};

const OWN_CHOICES: &str = "interface_font = \"JetBrains Mono\"\ninterface_text_size = 17\ncorner_roundness = 150\nelement_glow = true\n";

fn seed_settings(theme: &str, mode: &str) {
    std::fs::create_dir_all(config_directory()).expect("config directory");
    std::fs::write(
        config_directory().join("settings.toml"),
        format!("mode = \"{mode}\"\ntheme = \"{theme}\"\n{OWN_CHOICES}"),
    )
    .expect("seed settings");
}

/// The settings file without the theme choice itself.
fn saved_choices() -> Vec<String> {
    crate::storage::writer::settle();
    let mut choices: Vec<_> = std::fs::read_to_string(config_directory().join("settings.toml"))
        .expect("saved settings")
        .lines()
        .filter(|line| !line.starts_with("theme ="))
        .map(str::to_owned)
        .collect();
    choices.sort();
    choices
}

/// One window with the kinds of content a look changes.
struct Sample {
    window: gtk::Window,
    code: gtk::Label,
    icon: gtk::Image,
    tag: gtk::Image,
}

impl Sample {
    fn new() -> Self {
        let code = gtk::Label::new(Some("code"));
        code.add_css_class("monospace");
        let icon = primary_icon(icons::SEARCH, 16);
        let tag = primary_icon(icons::TAG_DOT, 16);
        set_custom_colored_icon(&tag, icons::TAG_DOT, "#d46b31");
        let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
        content.append(&code);
        content.append(&icon);
        content.append(&tag);
        let window = gtk::Window::builder().child(&content).build();
        present_window(&window);
        Self {
            window,
            code,
            icon,
            tag,
        }
    }

    fn font(&self) -> String {
        self.code.measure(gtk::Orientation::Horizontal, -1);
        self.code
            .pango_context()
            .font_description()
            .expect("label font")
            .to_string()
    }

    fn draws_pixel_icons(&self) -> bool {
        let pixel =
            |image: &gtk::Image| image.paintable().is_some_and(|icon| icon.is::<PixelIcon>());
        assert_eq!(pixel(&self.icon), pixel(&self.tag), "both icons switch");
        pixel(&self.icon)
    }

    fn appearance(&self) -> (String, [Option<gdk::Paintable>; 2], i32) {
        (
            self.font(),
            [self.icon.paintable(), self.tag.paintable()],
            self.icon.pixel_size(),
        )
    }
}

#[test]
fn a_look_changes_every_window_and_leaves_no_trace_when_another_theme_is_chosen() {
    gtk_test(
        "ui::theme::look::tests::a_look_changes_every_window_and_leaves_no_trace_when_another_theme_is_chosen",
        || {
            seed_settings("tokyo-night", "theme");
            let preferences = PreferenceManager::shared();
            let manager = ThemeManager::shared();
            preferences.set_text_size(TextSize::new(17));
            let saved = saved_choices();
            let samples = [Sample::new(), Sample::new()];
            let before = samples.each_ref().map(Sample::appearance);

            for (theme, pixel_font) in [("8bit-dark", true), ("pixel-light", false)] {
                manager.select_theme(theme);
                for sample in &samples {
                    assert!(sample.draws_pixel_icons(), "{theme}");
                    let font = sample.font();
                    assert_eq!(
                        font.contains("CozetteVector"),
                        pixel_font,
                        "{theme}: {font}"
                    );
                    assert_eq!(font.ends_with(" 13px"), pixel_font, "{theme}: {font}");
                }
                assert_eq!(saved_choices(), saved, "{theme}");
            }

            manager.select_theme("tokyo-night");
            assert_eq!(samples.each_ref().map(Sample::appearance), before);
            assert_eq!(saved_choices(), saved);
            for sample in samples {
                sample.window.destroy();
            }
        },
    );
}

#[test]
fn a_saved_look_applies_at_startup_over_the_users_own_choices() {
    gtk_test(
        "ui::theme::look::tests::a_saved_look_applies_at_startup_over_the_users_own_choices",
        || {
            seed_settings("8bit-light", "theme");
            let _manager = ThemeManager::shared();
            let sample = Sample::new();
            assert_eq!(Look::active(), Some(Look::EightBit));
            assert!(sample.draws_pixel_icons());
            assert!(sample.font().ends_with(" 13px"), "{}", sample.font());
            let preferences = PreferenceManager::shared();
            assert_eq!(
                preferences.interface_font().as_deref(),
                Some("JetBrains Mono")
            );
            assert_eq!(preferences.corner_roundness().percent(), 150);
            sample.window.destroy();
        },
    );
}

#[test]
fn day_and_night_switch_the_look_with_the_theme() {
    gtk_test_with_env(
        "ui::theme::look::tests::day_and_night_switch_the_look_with_the_theme",
        [("GSETTINGS_BACKEND", "memory")],
        || {
            // The user's own file replaces the bundled day theme and brings no look.
            std::fs::create_dir_all(themes_directory()).expect("themes directory");
            let own = toml::to_string(&crate::ui::theme::azure_tokens()).expect("theme file");
            std::fs::write(themes_directory().join("pixel-light.toml"), own).expect("own theme");
            seed_settings("pixel-dark", "system");
            let settings = gnome_interface_settings().expect("GNOME color scheme schema");
            let switch = |scheme: &str| {
                settings
                    .set_string(GNOME_COLOR_SCHEME_KEY, scheme)
                    .expect("set appearance");
            };
            switch("prefer-dark");
            let manager = ThemeManager::shared();
            let sample = Sample::new();
            assert!(sample.draws_pixel_icons());

            switch("prefer-light");
            super::super::tests::wait_for_live_theme(|| Look::active().is_none());
            assert!(!sample.draws_pixel_icons());

            switch("prefer-dark");
            super::super::tests::wait_for_live_theme(|| Look::active() == Some(Look::Pixel));
            assert!(sample.draws_pixel_icons());

            manager.select_theme("8bit-dark");
            let night = manager.appearance_tokens();
            switch("prefer-light");
            super::super::tests::wait_for_live_theme(|| manager.appearance_tokens() != night);
            assert_eq!(
                Look::active(),
                Some(Look::EightBit),
                "both halves have the look"
            );
            sample.window.destroy();
        },
    );
}

#[test]
fn a_preview_keeps_the_selected_themes_look_and_a_copied_theme_has_none() {
    gtk_test(
        "ui::theme::look::tests::a_preview_keeps_the_selected_themes_look_and_a_copied_theme_has_none",
        || {
            seed_settings("pixel-dark", "theme");
            let manager = ThemeManager::shared();
            let mut tokens = manager.starter_tokens();
            tokens.name = "Copy of Pixel".to_owned();
            manager.preview(&tokens);
            assert_eq!(Look::active(), Some(Look::Pixel));

            let id = super::super::tests::save_custom_theme(&manager, tokens).expect("saved copy");
            super::super::tests::wait_for_live_theme(|| manager.selected_id() == id);
            assert_eq!(Look::active(), None);
        },
    );
}

#[test]
fn eight_bit_text_keeps_the_fonts_own_size_or_doubles_it_for_large_text() {
    gtk_test(
        "ui::theme::look::tests::eight_bit_text_keeps_the_fonts_own_size_or_doubles_it_for_large_text",
        || {
            let settings = gtk::Settings::default().expect("GTK settings");
            for (dpi, saved, drawn) in [
                (96, 8, 13.0),
                (96, 19, 13.0),
                (96, 20, 26.0),
                (96, 48, 26.0),
                (120, 15, 13.0),
                (144, 15, 26.0),
            ] {
                settings.set_gtk_xft_dpi(dpi * 1024);
                assert_eq!(
                    Look::EightBit.text_px(TextSize::new(saved)),
                    Some(drawn),
                    "{saved}px at {dpi} DPI"
                );
            }
        },
    );
}

#[test]
fn gtk_accepts_every_rule_of_a_look() {
    gtk_test(
        "ui::theme::look::tests::gtk_accepts_every_rule_of_a_look",
        || {
            let looks: Vec<_> = ThemeManager::shared()
                .themes()
                .into_iter()
                .filter_map(|theme| theme.look)
                .collect();
            assert_eq!(looks.len(), 4);
            for look in looks {
                let provider = gtk::CssProvider::new();
                provider.connect_parsing_error(|_, section, error| {
                    panic!("{error} at {section:?}");
                });
                provider.load_from_string(&look.stylesheet(13.0, 32.0, 36.0));
            }
        },
    );
}
