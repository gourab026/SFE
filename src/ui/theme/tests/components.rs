// SPDX-License-Identifier: MIT

use gtk::prelude::*;

use crate::assets::{self, icons};
use crate::test_support::gtk_test;
use crate::ui::theme::{
    ThemeManager, ThemeTokens, azure_tokens, themes_directory, validate_tokens,
};

const COMPONENTS: [&str; 5] = [
    "folder_icon",
    "file_icon",
    "selection",
    "drop_target",
    "control_border",
];

#[expect(
    deprecated,
    reason = "GTK has no replacement API for resolving named CSS colors"
)]
fn named_color(widget: &gtk::Label, name: &str) -> gtk::gdk::RGBA {
    widget
        .style_context()
        .lookup_color(name)
        .unwrap_or_else(|| panic!("@{name} is defined"))
}

fn assert_color(actual: gtk::gdk::RGBA, hex: &str, alpha: f32, what: &str) {
    let expected = gtk::gdk::RGBA::parse(hex).expect("test color");
    let close = |left: f32, right: f32| (left - right).abs() < 0.01;
    assert!(
        close(actual.red(), expected.red())
            && close(actual.green(), expected.green())
            && close(actual.blue(), expected.blue())
            && close(actual.alpha(), alpha),
        "{what}: {actual} is not {hex} at alpha {alpha}"
    );
}

#[test]
fn component_colors_follow_the_theme_and_fall_back_to_the_previous_look() {
    gtk_test(
        "ui::theme::tests::components::component_colors_follow_the_theme_and_fall_back_to_the_previous_look",
        || {
            let directory = themes_directory();
            std::fs::create_dir_all(&directory).expect("themes directory");
            let mut plain = azure_tokens();
            plain.name = "Plain".to_owned();
            plain.accent = "#336699".to_owned();
            plain.highlight = "#224466".to_owned();
            plain.border = "#445566".to_owned();
            let mut styled = plain.clone();
            styled.name = "Styled".to_owned();
            styled.folder_icon = Some("#aa8855".to_owned());
            styled.file_icon = Some("#556677".to_owned());
            styled.selection = Some("#182330".to_owned());
            styled.drop_target = Some("#285955".to_owned());
            styled.control_border = Some("#222d3d".to_owned());
            for (id, tokens) in [("plain", &plain), ("styled", &styled)] {
                std::fs::write(
                    directory.join(format!("{id}.toml")),
                    toml::to_string_pretty(tokens).expect("theme file"),
                )
                .expect("written theme");
            }
            let manager = ThemeManager::shared();
            let window = gtk::Window::new();
            let label = gtk::Label::new(None);
            window.set_child(Some(&label));

            manager.select_theme("plain");
            assert_color(
                named_color(&label, "strata_folder_icon"),
                "#336699",
                1.0,
                "folder fallback",
            );
            assert_color(
                named_color(&label, "strata_file_icon"),
                "#336699",
                1.0,
                "file fallback",
            );
            assert_color(
                named_color(&label, "strata_selection"),
                "#336699",
                0.22,
                "selection fallback",
            );
            assert_color(
                named_color(&label, "strata_drop_target"),
                "#224466",
                0.72,
                "drop fallback",
            );
            assert_color(
                named_color(&label, "strata_control_border"),
                "#445566",
                1.0,
                "border fallback",
            );
            assert_eq!(assets::entry_icon_color(icons::FOLDER), "#336699");
            assert_eq!(assets::entry_icon_color(icons::FILE_CODE), "#336699");

            manager.select_theme("styled");
            assert_color(
                named_color(&label, "strata_folder_icon"),
                "#aa8855",
                1.0,
                "folder",
            );
            assert_color(
                named_color(&label, "strata_file_icon"),
                "#556677",
                1.0,
                "file",
            );
            assert_color(
                named_color(&label, "strata_selection"),
                "#182330",
                1.0,
                "selection",
            );
            assert_color(
                named_color(&label, "strata_drop_target"),
                "#285955",
                1.0,
                "drop target",
            );
            assert_color(
                named_color(&label, "strata_control_border"),
                "#222d3d",
                1.0,
                "control border",
            );
            assert_eq!(assets::entry_icon_color(icons::FOLDER), "#aa8855");
            assert_eq!(assets::entry_icon_color(icons::FOLDER_LOCK), "#aa8855");
            assert_eq!(assets::entry_icon_color(icons::FILE_CODE), "#556677");
            assert_eq!(
                assets::primary_icon_color(),
                "#336699",
                "interface icons keep the accent"
            );
            window.destroy();
        },
    );
}

#[test]
fn component_colors_are_optional_validated_and_kept_in_theme_files() {
    let source = r##"
name = "Components"
background = "#101622"
surface = "#0d1117"
text = "#dbe1e4"
accent = "#83e6ce"
muted = "#223345"
highlight = "#182330"
border = "#222d3d"
dim_text = "#6a8aab"
"##;
    let plain: ThemeTokens = toml::from_str(source).expect("theme without components");
    let written = toml::to_string(&plain).expect("serialize theme");
    for component in COMPONENTS {
        assert!(
            !written.contains(component),
            "{component} is left out when unset"
        );
    }
    let with_components = format!(
        "{source}{}",
        COMPONENTS
            .iter()
            .map(|component| format!("{component} = \"#94815e\"\n"))
            .collect::<String>()
    );
    let tokens: ThemeTokens = toml::from_str(&with_components).expect("theme with components");
    assert!(validate_tokens(&tokens).is_ok());
    let restored: ThemeTokens =
        toml::from_str(&toml::to_string(&tokens).expect("serialize")).expect("restore");
    assert_eq!(restored, tokens);
    for component in COMPONENTS {
        let invalid: ThemeTokens =
            toml::from_str(&format!("{source}{component} = \"not-a-color\"\n")).expect("parse");
        assert!(validate_tokens(&invalid).is_err(), "{component}");
    }
}
