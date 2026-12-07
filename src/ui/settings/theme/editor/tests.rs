// SPDX-License-Identifier: MIT

use super::*;
use crate::test_support::gtk_test;
use sourceview5::prelude::*;

fn foreground(buffer: &sourceview5::Buffer, style: &str) -> Option<glib::GString> {
    buffer
        .style_scheme()
        .expect("installed source scheme")
        .style(style)
        .expect("syntax style")
        .foreground()
}

#[test]
fn syntax_pickers_preview_cancel_and_save_to_custom_theme() {
    gtk_test(
        "ui::settings::theme::editor::tests::syntax_pickers_preview_cancel_and_save_to_custom_theme",
        || {
            let manager = ThemeManager::shared();
            manager.set_follow_omarchy(false);
            manager.select_theme("azure-glow");
            let buffers = [
                crate::ui::theme::new_source_buffer(),
                crate::ui::theme::new_source_buffer(),
            ];
            crate::storage::writer::settle();
            let original = foreground(&buffers[0], "def:string");
            let ThemeEditor {
                revealer: editor,
                fields,
                ..
            } = theme_editor(manager.clone());
            for (_, picker, label) in field_cells(&fields) {
                if label.text().starts_with("Syntax ") {
                    picker.set_rgba(&gdk::RGBA::parse("#123abc").expect("fixture color"));
                }
            }
            crate::storage::writer::settle();
            for buffer in &buffers {
                for style in [
                    "def:statement",
                    "def:string",
                    "def:constant",
                    "def:type",
                    "def:preprocessor",
                ] {
                    assert_eq!(foreground(buffer, style).as_deref(), Some("#123abc"));
                }
            }
            manager.cancel_preview();
            crate::storage::writer::settle();
            for buffer in &buffers {
                assert_eq!(foreground(buffer, "def:string"), original);
            }
            let panel = editor.child().expect("editor panel");
            let name = panel
                .first_child()
                .expect("editor header")
                .next_sibling()
                .expect("name entry")
                .downcast::<gtk::Entry>()
                .expect("entry widget");
            name.set_text("Syntax fixture");
            let save = panel
                .last_child()
                .expect("editor actions")
                .last_child()
                .expect("save action")
                .downcast::<gtk::Button>()
                .expect("save button");
            save.emit_clicked();
            crate::storage::writer::settle();
            let source = std::fs::read_to_string(
                glib::user_config_dir()
                    .join(strata_core::product::DIR_NAME)
                    .join("themes/syntax-fixture.toml"),
            )
            .expect("saved custom theme");
            let restored: ThemeTokens = toml::from_str(&source).expect("valid custom theme");
            for color in [
                restored.syntax_keyword,
                restored.syntax_string,
                restored.syntax_constant,
                restored.syntax_type,
                restored.syntax_preprocessor,
            ] {
                assert_eq!(color.as_deref(), Some("#123abc"));
            }
            let rebuilt = crate::ui::theme::new_source_buffer();
            assert_eq!(
                foreground(&rebuilt, "def:string").as_deref(),
                Some("#123abc")
            );
        },
    );
}

fn field_cells(fields: &gtk::FlowBox) -> Vec<(gtk::Widget, gtk::ColorDialogButton, gtk::Label)> {
    std::iter::successors(fields.first_child(), gtk::Widget::next_sibling)
        .map(|cell| {
            let row = cell.first_child().expect("color field row");
            let picker = row
                .first_child()
                .and_downcast::<gtk::ColorDialogButton>()
                .expect("color picker");
            let label = row
                .last_child()
                .and_downcast::<gtk::Label>()
                .expect("field label");
            (cell, picker, label)
        })
        .collect()
}

fn accent_picker(fields: &gtk::FlowBox) -> gtk::ColorDialogButton {
    field_cells(fields)
        .into_iter()
        .find_map(|(_, picker, label)| (label.text() == "Accent").then_some(picker))
        .expect("accent field")
}

#[cfg(feature = "qa")]
#[test]
fn each_color_cell_is_named_once_after_its_field() {
    gtk_test(
        "ui::settings::theme::editor::tests::each_color_cell_is_named_once_after_its_field",
        || {
            let ThemeEditor { fields, .. } = theme_editor(ThemeManager::shared());
            let cells = field_cells(&fields);
            assert_eq!(cells.len(), ColorField::ALL.len());
            for (cell, _, label) in cells {
                assert_eq!(
                    crate::ui::accessibility::qa::naming(&cell).and_then(|naming| naming.label),
                    Some(label.text().to_string())
                );
            }
        },
    );
}

#[test]
fn dismissing_the_editor_discards_the_preview_and_resets_the_form() {
    gtk_test(
        "ui::settings::theme::editor::tests::dismissing_the_editor_discards_the_preview_and_resets_the_form",
        || {
            let manager = ThemeManager::shared();
            manager.set_follow_omarchy(false);
            manager.select_theme("azure-glow");
            let saved = manager.active_model_palette();
            let saved_accent = gdk::RGBA::parse(
                manager
                    .current_tokens()
                    .expect("selected theme tokens")
                    .accent
                    .as_str(),
            )
            .expect("saved accent");
            let ThemeEditor {
                revealer: editor,
                fields,
                ..
            } = theme_editor(manager.clone());
            editor.set_reveal_child(true);
            let panel = editor.child().expect("editor panel");
            let name = panel
                .first_child()
                .and_then(|header| header.next_sibling())
                .and_downcast::<gtk::Entry>()
                .expect("name entry");
            let cancel = panel
                .last_child()
                .and_then(|actions| actions.first_child())
                .and_downcast::<gtk::Button>()
                .expect("cancel button");

            accent_picker(&fields).set_rgba(&gdk::RGBA::parse("#13579b").expect("fixture"));
            name.set_text("Draft");
            assert_eq!(manager.active_model_palette().accent, 0x13579b);
            cancel.emit_clicked();

            let mut failures = Vec::new();
            if manager.active_model_palette() != saved {
                failures.push("the preview is still applied".to_owned());
            }
            if editor.reveals_child() {
                failures.push("the editor is still revealed".to_owned());
            }
            if accent_picker(&fields).rgba() != saved_accent {
                failures.push(format!(
                    "the accent picker keeps {} instead of the selected theme's {}",
                    accent_picker(&fields).rgba(),
                    saved_accent
                ));
            }
            if !name.text().is_empty() {
                failures.push(format!("the name entry keeps {:?}", name.text()));
            }
            assert!(
                failures.is_empty(),
                "Cancel must discard the preview and reset the form:\n{}",
                failures.join("\n")
            );
        },
    );
}

#[test]
fn dismissing_an_editor_keeps_another_editors_preview() {
    gtk_test(
        "ui::settings::theme::editor::tests::dismissing_an_editor_keeps_another_editors_preview",
        || {
            let manager = ThemeManager::shared();
            manager.set_follow_omarchy(false);
            manager.select_theme("azure-glow");
            for superseded in [false, true] {
                let editing = theme_editor(manager.clone());
                let other = theme_editor(manager.clone());
                (editing.reveal)();
                (other.reveal)();
                if superseded {
                    accent_picker(&other.fields)
                        .set_rgba(&gdk::RGBA::parse("#2468ac").expect("fixture"));
                }
                accent_picker(&editing.fields)
                    .set_rgba(&gdk::RGBA::parse("#13579b").expect("fixture"));
                assert!(manager.is_previewing());

                (other.dismiss)();
                assert!(
                    manager.is_previewing(),
                    "superseded: {superseded}: another window's preview stays applied"
                );
                assert!(!other.revealer.reveals_child());

                (editing.dismiss)();
                assert!(!manager.is_previewing(), "superseded: {superseded}");
            }
        },
    );
}

struct PartCell {
    picker: gtk::ColorDialogButton,
    reset: gtk::Button,
}

fn part_cells(panel: &gtk::Widget) -> Vec<PartCell> {
    let section = std::iter::successors(panel.first_child(), gtk::Widget::next_sibling)
        .find(|child| child.has_css_class("theme-part-fields"))
        .expect("part section");
    let grid = section.last_child().expect("part grid");
    std::iter::successors(grid.first_child(), gtk::Widget::next_sibling)
        .map(|cell| {
            let row = cell.first_child().expect("part row");
            PartCell {
                picker: row.first_child().and_downcast().expect("part picker"),
                reset: row.last_child().and_downcast().expect("reset button"),
            }
        })
        .collect()
}

fn save_draft(panel: &gtk::Widget, name: &str) -> ThemeTokens {
    panel
        .first_child()
        .and_then(|header| header.next_sibling())
        .and_downcast::<gtk::Entry>()
        .expect("name entry")
        .set_text(name);
    panel
        .last_child()
        .and_then(|actions| actions.last_child())
        .and_downcast::<gtk::Button>()
        .expect("save button")
        .emit_clicked();
    crate::storage::writer::settle();
    let id = name.to_lowercase().replace(' ', "-");
    let source = std::fs::read_to_string(
        glib::user_config_dir()
            .join(strata_core::product::DIR_NAME)
            .join(format!("themes/{id}.toml")),
    )
    .expect("saved custom theme");
    assert!(
        !["folder_icon", "selection", "drop_target", "control_border"]
            .iter()
            .any(|key| source.contains(key)),
        "untouched parts are not written: {source}"
    );
    toml::from_str(&source).expect("valid custom theme")
}

#[test]
fn part_colors_stay_unset_until_chosen_and_reset_to_the_theme() {
    gtk_test(
        "ui::settings::theme::editor::tests::part_colors_stay_unset_until_chosen_and_reset_to_the_theme",
        || {
            let manager = ThemeManager::shared();
            manager.set_follow_omarchy(false);
            manager.select_theme("azure-glow");
            let ThemeEditor {
                revealer, fields, ..
            } = theme_editor(manager.clone());
            let panel = revealer.child().expect("editor panel");
            let parts = part_cells(&panel);
            assert_eq!(parts.len(), parts::PartField::ALL.len());
            assert!(parts.iter().all(|part| !part.reset.is_visible()));

            accent_picker(&fields).set_rgba(&gdk::RGBA::parse("#40a0f0").expect("fixture color"));
            assert_eq!(
                color_to_hex(&parts[0].picker.rgba().to_string()),
                "#40a0f0",
                "an unset folder color shows the accent it follows"
            );

            parts[0]
                .picker
                .set_rgba(&gdk::RGBA::parse("#123abc").expect("fixture color"));
            assert!(parts[0].reset.is_visible());
            assert_eq!(crate::assets::entry_icon_color("strata-folder"), "#123abc");
            parts[0].reset.emit_clicked();
            assert!(!parts[0].reset.is_visible());
            assert_eq!(crate::assets::entry_icon_color("strata-folder"), "#40a0f0");

            parts[1]
                .picker
                .set_rgba(&gdk::RGBA::parse("#abcdef").expect("fixture color"));
            let saved = save_draft(&panel, "Parts fixture");
            assert_eq!(saved.file_icon.as_deref(), Some("#abcdef"));
            assert_eq!(saved.folder_icon, None);
        },
    );
}

#[test]
fn readability_warning_follows_the_draft() {
    gtk_test(
        "ui::settings::theme::editor::tests::readability_warning_follows_the_draft",
        || {
            let manager = ThemeManager::shared();
            manager.set_follow_omarchy(false);
            manager.select_theme("azure-glow");
            let ThemeEditor {
                revealer, fields, ..
            } = theme_editor(manager.clone());
            let panel = revealer.child().expect("editor panel");
            let warning = std::iter::successors(panel.first_child(), gtk::Widget::next_sibling)
                .find(|child| child.has_css_class("theme-editor-warning"))
                .and_downcast::<gtk::Label>()
                .expect("readability warning");
            assert!(!warning.is_visible());
            let text = field_cells(&fields)
                .into_iter()
                .find_map(|(_, picker, label)| (label.text() == "Text").then_some(picker))
                .expect("text field");
            let background = manager.starter_tokens().background;
            text.set_rgba(&gdk::RGBA::parse(&background).expect("theme color"));
            assert!(warning.is_visible());
            assert!(
                warning
                    .text()
                    .contains("Text is hard to read on the background")
            );
            let readable = if super::super::theme_background_is_light(&background) {
                "#000000"
            } else {
                "#ffffff"
            };
            text.set_rgba(&gdk::RGBA::parse(readable).expect("fixture color"));
            assert!(!warning.is_visible(), "{}", warning.text());
        },
    );
}

#[test]
fn accent_quick_tweak_opens_the_editor_with_only_the_accent_changed() {
    gtk_test(
        "ui::settings::theme::editor::tests::accent_quick_tweak_opens_the_editor_with_only_the_accent_changed",
        || {
            let manager = ThemeManager::shared();
            manager.set_follow_omarchy(false);
            manager.select_theme("azure-glow");
            let mut expected = starter_tokens(&manager);
            let ThemeEditor {
                revealer,
                set_accent,
                ..
            } = theme_editor(manager.clone());
            set_accent("#dc8a78");
            assert!(revealer.reveals_child());
            assert!(manager.is_previewing());
            let saved = save_draft(&revealer.child().expect("editor panel"), "Accent fixture");
            expected.name = "Accent fixture".to_owned();
            expected.accent = "#dc8a78".to_owned();
            assert_eq!(saved, expected);
        },
    );
}
