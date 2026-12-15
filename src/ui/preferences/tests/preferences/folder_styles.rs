// SPDX-License-Identifier: MIT

use super::*;
use crate::ui::preferences::{ItemStyle, StyleEdit};

fn style(color: Option<&str>, icon: Option<&str>) -> ItemStyle {
    ItemStyle {
        color: color.map(str::to_owned),
        icon: icon.map(str::to_owned),
    }
}

fn set(manager: &Rc<PreferenceManager>, paths: &[&str], style: &ItemStyle, edit: StyleEdit) {
    manager.set_item_styles(paths.iter().map(|path| (path.into(), style.clone())), edit);
}

#[test]
fn a_folder_uses_its_own_style_then_a_name_rule_then_the_folder_above() {
    gtk_test(
        "ui::preferences::tests::preferences::folder_styles::a_folder_uses_its_own_style_then_a_name_rule_then_the_folder_above",
        || {
            let manager = PreferenceManager::shared();
            let shared = style(Some("red;subfolders"), Some("strata-star"));
            let pattern = style(Some("green"), None);
            let exact = style(Some("blue;shape=vault"), None);
            let own = style(None, Some("emoji:🚀"));
            set(&manager, &["/work"], &shared, StyleEdit::Step);
            set(&manager, &["/work/target"], &own, StyleEdit::Step);
            set(
                &manager,
                &["/alone"],
                &style(Some("red"), None),
                StyleEdit::Step,
            );
            manager.set_folder_rule("tar*", Some(pattern.clone()));
            manager.set_folder_rule("Target", Some(exact.clone()));

            for (path, expected) in [
                ("/work", &shared),
                ("/work/a/b", &shared),
                ("/work/tarball", &pattern),
                ("/work/a/target", &exact),
                ("/work/target", &own),
                ("/alone/inside", &ItemStyle::default()),
                ("/workshop", &ItemStyle::default()),
            ] {
                assert_eq!(&manager.folder_style(Path::new(path)), expected, "{path}");
            }
            assert!(
                manager.item_style(Path::new("/work/a")).is_empty(),
                "a shared style is not copied to the folders inside"
            );

            manager.set_folder_rule("Target", None);
            assert_eq!(manager.folder_style(Path::new("/work/a/target")), pattern);
        },
    );
}

#[test]
fn undo_takes_back_a_whole_batch_and_a_whole_drag() {
    gtk_test(
        "ui::preferences::tests::preferences::folder_styles::undo_takes_back_a_whole_batch_and_a_whole_drag",
        || {
            let manager = PreferenceManager::shared();
            let batch = ["/a", "/b"];
            let paths: Vec<PathBuf> = batch.iter().map(PathBuf::from).collect();
            let of = |path: &str| manager.item_style(Path::new(path));
            let (red, blue) = (style(Some("red"), None), style(Some("blue"), None));
            set(&manager, &["/a"], &red, StyleEdit::Step);
            set(&manager, &batch, &blue, StyleEdit::Step);
            set(&manager, &batch, &blue, StyleEdit::Step);
            for size in [110, 120, 130] {
                let dragged = style(Some("blue"), Some(&format!("strata-star;size={size}")));
                set(&manager, &batch, &dragged, StyleEdit::Slide);
            }

            manager.undo_item_styles(&paths);
            assert_eq!((of("/a"), of("/b")), (blue.clone(), blue.clone()));
            manager.undo_item_styles(&paths);
            assert_eq!((of("/a"), of("/b")), (red.clone(), ItemStyle::default()));
            assert!(!manager.can_undo_item_styles(&paths));

            assert!(manager.can_undo_item_styles(&["/a".into()]));
            manager.undo_item_styles(&["/a".into()]);
            assert!(of("/a").is_empty());
        },
    );
}

#[test]
fn pictures_stay_in_use_while_undo_rules_or_saved_styles_need_them() {
    gtk_test(
        "ui::preferences::tests::preferences::folder_styles::pictures_stay_in_use_while_undo_rules_or_saved_styles_need_them",
        || {
            let manager = PreferenceManager::shared();
            let picture = |digit: &str| style(None, Some(&format!("picture:{}", digit.repeat(32))));
            set(&manager, &["/a"], &picture("1"), StyleEdit::Step);
            set(&manager, &["/a"], &ItemStyle::default(), StyleEdit::Step);
            manager.set_folder_rule("photos", Some(picture("2")));
            manager.set_saved_folder_style("Mine", Some(picture("3")));
            let used = manager.pictures_in_use();
            for digit in ["1", "2", "3"] {
                assert!(used.contains(&digit.repeat(32)), "picture {digit}");
            }
            manager.set_saved_folder_style("Mine", None);
            assert!(!manager.pictures_in_use().contains(&"3".repeat(32)));
        },
    );
}

#[test]
fn icons_sfe_does_not_offer_are_ignored() {
    gtk_test(
        "ui::preferences::tests::preferences::folder_styles::icons_sfe_does_not_offer_are_ignored",
        || {
            let manager = PreferenceManager::shared();
            let path = Path::new("/a");
            manager.set_custom_icon(path, Some("folder-from-system-theme"));
            assert_eq!(manager.custom_icon(path), None);
            assert_eq!(manager.item_style(path).symbol(), None);
        },
    );
}
