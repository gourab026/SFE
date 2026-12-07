// SPDX-License-Identifier: MIT

use std::{cell::RefCell, fs, time::Duration};

use super::*;
use crate::test_support::gtk_test;
use crate::ui::theme::{azure_tokens, library::themes_directory};

fn wait<T: 'static>(start: impl FnOnce(Box<dyn FnOnce(T)>)) -> T {
    let result = Rc::new(RefCell::new(None));
    let slot = result.clone();
    start(Box::new(move |value| {
        slot.replace(Some(value));
    }));
    let context = glib::MainContext::default();
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while result.borrow().is_none() && std::time::Instant::now() < deadline {
        crate::storage::writer::settle();
        context.iteration(false);
    }
    result.take().expect("the transfer finishes")
}

fn import(manager: &Rc<ThemeManager>, path: &Path) -> io::Result<String> {
    let path = path.to_path_buf();
    wait(|done| manager.import_theme(path, done))
}

fn theme_file(name: &str, accent: &str) -> String {
    let mut tokens = azure_tokens();
    tokens.name = name.to_owned();
    tokens.accent = accent.to_owned();
    toml::to_string_pretty(&tokens).expect("fixture theme")
}

fn saved_files() -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(themes_directory())
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

#[test]
fn imports_add_a_new_theme_and_never_replace_one() {
    gtk_test(
        "ui::theme::transfer::tests::imports_add_a_new_theme_and_never_replace_one",
        || {
            let manager = ThemeManager::shared();
            manager.set_follow_omarchy(false);
            let source = tempfile::tempdir().expect("fixture directory");
            let first = source.path().join("first.toml");
            fs::write(&first, theme_file("Imported fixture", "#123abc")).expect("fixture");

            let id = import(&manager, &first).expect("valid theme imports");
            assert_eq!(
                manager.current_tokens().expect("selected").accent,
                "#123abc"
            );
            let saved = themes_directory().join(format!("{id}.toml"));
            let original = fs::read(&saved).expect("saved theme");

            let second = source.path().join("second.toml");
            fs::write(&second, theme_file("Imported fixture", "#abcdef")).expect("fixture");
            let other = import(&manager, &second).expect("same name imports");
            assert_ne!(other, id);
            assert_eq!(fs::read(&saved).expect("first theme"), original);
        },
    );
}

#[test]
fn imports_refuse_files_that_are_not_themes() {
    gtk_test(
        "ui::theme::transfer::tests::imports_refuse_files_that_are_not_themes",
        || {
            let manager = ThemeManager::shared();
            let source = tempfile::tempdir().expect("fixture directory");
            let bad_color = theme_file("Bad", "#123abc").replace("#123abc", "not a color");
            let oversized = format!(
                "# {}\n{}",
                "x".repeat(IMPORT_LIMIT as usize),
                theme_file("Huge", "#123abc")
            );
            let pipe = source.path().join("pipe.toml");
            let made = std::process::Command::new("mkfifo")
                .arg(&pipe)
                .status()
                .expect("mkfifo runs");
            assert!(made.success());
            let before = saved_files();
            for (name, contents) in [
                ("bad-color.toml", Some(bad_color)),
                ("oversized.toml", Some(oversized)),
                (
                    "binary.toml",
                    Some(String::from_utf8_lossy(&[0xff, 0, 1]).into()),
                ),
                ("pipe.toml", None),
                ("/dev/null", None),
                ("", None),
            ] {
                let path = source.path().join(name);
                if let Some(contents) = contents {
                    fs::write(&path, contents).expect("fixture");
                }
                let error = import(&manager, &path).expect_err(name);
                assert_eq!(error.kind(), io::ErrorKind::InvalidInput, "{name}: {error}");
            }
            assert_eq!(saved_files(), before, "a refused import writes nothing");
        },
    );
}

#[test]
fn export_writes_the_current_theme() {
    gtk_test(
        "ui::theme::transfer::tests::export_writes_the_current_theme",
        || {
            let manager = ThemeManager::shared();
            manager.set_follow_omarchy(false);
            manager.select_theme("sfe-tide");
            let target = tempfile::tempdir().expect("fixture directory");
            let path = target.path().join("tide.toml");
            let destination = path.clone();
            wait(|done| manager.export_theme(destination, done)).expect("export");
            let exported: ThemeTokens =
                toml::from_str(&fs::read_to_string(&path).expect("exported file"))
                    .expect("exported theme parses");
            assert_eq!(exported, manager.appearance_tokens());
        },
    );
}
