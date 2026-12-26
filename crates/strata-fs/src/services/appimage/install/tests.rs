// SPDX-License-Identifier: MIT

use super::*;
use crate::sandbox::appimage_launcher::AppImageLauncher;
use crate::services::appimage::Details;

struct Home {
    folder: tempfile::TempDir,
    places: Places,
}

/// Stands in for the trash, which a test must not fill.
fn set_aside(path: &Path) -> io::Result<()> {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".trashed");
    fs::rename(path, path.with_file_name(name))
}

impl Home {
    fn new() -> Self {
        let folder = tempfile::tempdir().expect("a temporary folder");
        let places = Places {
            apps: folder.path().join("Applications"),
            entries: folder.path().join("entries"),
            icons: folder.path().join("icons"),
            trash: set_aside,
        };
        fs::create_dir(folder.path().join("Downloads")).expect("a folder");
        Self { folder, places }
    }

    fn download(&self, file: &str, app: &str, contents: &str) -> Found {
        let path = self.folder.path().join("Downloads").join(file);
        fs::write(&path, contents).expect("a download");
        found(path, app)
    }

    fn app(&self, file: &str) -> PathBuf {
        self.places.apps.join(file)
    }
}

fn found(path: PathBuf, app: &str) -> Found {
    let launcher = AppImageLauncher {
        file_name: "app.desktop".into(),
        contents: format!("[Desktop Entry]\nName={app}\nExec=AppRun %U\n"),
    };
    Found {
        details: Details::new(&path, Some(&launcher), Some(b"icon".to_vec())),
        path,
        obstacle: None,
        size: 0,
        variables: Vec::new(),
    }
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

#[test]
fn installing_moves_the_app_and_uninstalling_takes_everything_away() {
    let home = Home::new();
    let download = home.download("Todo.AppImage", "Todo", "one");
    let app = home.places.install(&download).expect("installed");

    assert_eq!(app.path, home.app("Todo.AppImage"));
    assert!(!download.path.exists());
    let mode = fs::metadata(&app.path).expect("the app").permissions();
    assert_ne!(mode.mode() & 0o100, 0);
    assert_eq!(home.places.own_at(&app.path), Some(app.clone()));
    let left = fs::read_dir(&home.places.apps).expect("the folder").count();
    assert_eq!(left, 1);

    home.places.uninstall(&app).expect("uninstalled");
    assert!(app.path.with_file_name("Todo.AppImage.trashed").exists());
    assert!(!app.entry.exists());
    let icons = fs::read_dir(&home.places.icons).expect("the icons").count();
    assert_eq!(icons, 0);
}

#[test]
fn a_new_version_replaces_only_the_same_app() {
    let home = Home::new();
    let first = home.download("Todo-1.AppImage", "Todo", "one");
    let first = home.places.install(&first).expect("installed");
    let other = home.download("Other.AppImage", "Other", "other");
    let other = home.places.install(&other).expect("installed");

    let second = home.download("Todo-2.AppImage", "Todo", "two");
    assert_eq!(home.places.earlier_version(&second), Some(first.clone()));
    let second = home.places.install(&second).expect("installed");

    assert_eq!(second.entry, first.entry);
    assert_eq!(read(&second.path), "two");
    assert_eq!(home.places.own_at(&second.path), Some(second));
    assert!(!first.path.exists());
    assert!(home.app("Todo-1.AppImage.trashed").exists());
    assert_eq!(read(&other.path), "other");
}

#[test]
fn a_file_with_the_same_name_is_never_overwritten() {
    let home = Home::new();
    fs::create_dir(&home.places.apps).expect("a folder");
    fs::write(home.app("Todo.AppImage"), "mine").expect("a file");
    let download = home.download("Todo.AppImage", "Todo", "one");
    let app = home.places.install(&download).expect("installed");
    assert_eq!(read(&home.app("Todo.AppImage")), "mine");
    assert_eq!(app.path, home.app("Todo-1.AppImage"));
    assert_eq!(read(&app.path), "one");
}

#[test]
fn a_failed_install_leaves_the_earlier_version_working() {
    let home = Home::new();
    let first = home.download("Todo-1.AppImage", "Todo", "one");
    let first = home.places.install(&first).expect("installed");
    let second = home.download("Todo-2.AppImage", "Todo", "two");
    // Nothing can be written over a folder that is not empty.
    fs::remove_file(&first.entry).expect("removed");
    fs::create_dir_all(first.entry.join("inside")).expect("a folder");

    assert!(home.places.install(&second).is_err());
    assert_eq!(read(&first.path), "one");
}

#[test]
fn an_app_reached_through_a_link_is_copied() {
    let home = Home::new();
    let real = home.download("Todo.AppImage", "Todo", "one");
    let link = real.path.with_file_name("Link.AppImage");
    std::os::unix::fs::symlink(&real.path, &link).expect("a link");
    let app = home.places.install(&found(link.clone(), "Todo"));
    let app = app.expect("installed");
    assert!(!app.path.is_symlink());
    assert_eq!(read(&app.path), "one");
    assert!(link.is_symlink() && real.path.exists());
}

#[test]
fn an_app_from_another_tool_is_known_but_not_ours_to_remove() {
    let home = Home::new();
    fs::create_dir(&home.places.entries).expect("a folder");
    let path = home.app("Todo.AppImage");
    let entry = home.places.entries.join("appimagekit_todo.desktop");
    let contents = format!(
        "[Desktop Entry]\nName=Todo\nExec={} --no-sandbox %U\n",
        path.display()
    );
    fs::write(&entry, contents).expect("an entry");
    let app = home.places.installed_at(&path).expect("listed");
    assert_eq!((app.entry, app.own), (entry, false));
    assert_eq!(home.places.own_at(&path), None);
}

#[test]
fn a_shortcut_to_an_installed_app_is_that_app() {
    let home = Home::new();
    let download = home.download("Todo.AppImage", "Todo", "one");
    let app = home.places.install(&download).expect("installed");
    let link = download.path.with_file_name("Shortcut.AppImage");
    std::os::unix::fs::symlink(&app.path, &link).expect("a link");
    assert_eq!(home.places.installed_at(&link), Some(app.clone()));

    home.places
        .install(&found(link.clone(), "Todo"))
        .expect("installed again");
    assert_eq!(read(&app.path), "one");
    assert_eq!(read(&link), "one");
}
