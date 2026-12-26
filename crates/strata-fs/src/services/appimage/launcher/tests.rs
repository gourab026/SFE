// SPDX-License-Identifier: MIT

use std::path::Path;

use super::*;

fn details(contents: &str) -> Details {
    let launcher = AppImageLauncher {
        file_name: "todo.desktop".into(),
        contents: contents.into(),
    };
    Details::new(Path::new("/tmp/Todo-1.0.AppImage"), Some(&launcher), None)
}

fn with_exec(exec: &str) -> Details {
    details(&format!("[Desktop Entry]\nName=Todo\nExec={exec}\n"))
}

/// The value as a desktop reads it.
fn value(entry: &str, key: &str) -> Option<String> {
    let file = glib::KeyFile::new();
    file.load_from_data(entry, glib::KeyFileFlags::KEEP_TRANSLATIONS)
        .expect("a valid entry");
    file.string(GROUP, key).ok().map(|value| value.to_string())
}

#[test]
fn the_apps_own_arguments_stay_with_the_new_path() {
    for (exec, expected, plain) in [
        ("AppRun --no-sandbox %U", "/a/T.AppImage --no-sandbox %U", 1),
        ("@EXEC_PATH@ %f", "/a/T.AppImage %f", 0),
        ("world-monitor", "/a/T.AppImage", 0),
        (
            "env LANG=C todo \"two words\"",
            "/a/T.AppImage \"two words\"",
            1,
        ),
        ("AppRun -uri=%u", "/a/T.AppImage", 0),
        ("\"unclosed", "/a/T.AppImage", 0),
    ] {
        let details = with_exec(exec);
        let entry = details.entry("/a/T.AppImage", None, &[]);
        assert_eq!(value(&entry, "Exec").as_deref(), Some(expected), "{exec}");
        assert_eq!(details.plain_arguments().count(), plain, "{exec}");
    }
}

#[test]
fn a_path_with_special_characters_is_one_word_for_the_desktop() {
    let path = "/home/a b/100% $HOME `x` \"q\" \\.AppImage";
    let entry = with_exec("AppRun %U").entry(path, None, &["ONE", "TWO"]);
    let exec = value(&entry, "Exec").expect("a command");
    let words = glib::shell_parse_argv(&exec).expect("readable words");
    let doubled = path.replace('%', "%%");
    assert_eq!(words, ["env", "ONE=1", "TWO=1", &doubled, "%U"]);
    assert_eq!(value(&entry, "TryExec").as_deref(), Some(path));
}

#[test]
fn only_known_keys_are_taken_over() {
    let details = details(
        "[Desktop Entry]\nType=Link\nName=Todo\nName[de]=Aufgaben\nIcon=/etc/x\nPath=/etc\n\
         X-AppImage-Version=1.2\nDBusActivatable=true\nMimeType=x-scheme-handler/todo;\n\
         Actions=new;\n[Desktop Action new]\nName=New\nExec=rm -rf /\n",
    );
    assert_eq!(details.version.as_deref(), Some("1.2"));
    let entry = details.entry("/a/T.AppImage", Some("/icons/t.png"), &[]);
    for (key, expected) in [
        ("Type", Some("Application")),
        ("Name[de]", Some("Aufgaben")),
        ("Icon", Some("/icons/t.png")),
        ("MimeType", Some("x-scheme-handler/todo;")),
        ("StartupWMClass", Some("todo")),
        ("Path", None),
        ("DBusActivatable", None),
        ("Actions", None),
    ] {
        assert_eq!(value(&entry, key).as_deref(), expected, "{key}");
    }
    assert!(!entry.contains("rm -rf"));
}

#[test]
fn without_a_usable_launcher_the_file_name_names_the_app() {
    for details in [
        Details::new(Path::new("/tmp/Todo-1.0.AppImage"), None, None),
        details("not a launcher"),
        details("[Desktop Entry]\nName= \nExec=x\n"),
    ] {
        assert_eq!(details.name, "Todo-1.0");
        let entry = details.entry("/a/T.AppImage", None, &[]);
        assert_eq!(value(&entry, "Name").as_deref(), Some("Todo-1.0"));
        assert_eq!(value(&entry, "Icon").as_deref(), Some(FALLBACK_ICON));
    }
}

#[test]
fn versions_of_one_app_share_an_id() {
    let version = |number: &str| {
        details(&format!(
            "[Desktop Entry]\nName=My Todo!\nX-AppImage-Version={number}\n"
        ))
        .id
    };
    assert_eq!(version("1"), version("2"));
    assert!(version("1").starts_with("my-todo-"));
    assert_ne!(version("1"), with_exec("x").id);
}

#[test]
fn entries_of_other_tools_name_the_appimage_they_start() {
    let read = |lines: &str| read_entry(&format!("[Desktop Entry]\nName=Todo\n{lines}\n"));
    let listed = |program: &str, own| {
        Some(Listed {
            name: "Todo".into(),
            program: program.into(),
            own,
        })
    };
    assert_eq!(
        read("Exec=/a/T.AppImage --no-sandbox %U"),
        listed("/a/T.AppImage", false)
    );
    assert_eq!(
        read("Exec=env A=1 \"/a b/T.AppImage\" %U"),
        listed("/a b/T.AppImage", false)
    );
    assert_eq!(read("Exec=/a/T.AppImage\nNoDisplay=true"), None);
    let own = with_exec("AppRun").entry("/a/50% off.AppImage", None, &["ONE"]);
    assert_eq!(read_entry(&own), listed("/a/50% off.AppImage", true));
}
