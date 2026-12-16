// SPDX-License-Identifier: MIT

use std::{
    fs,
    os::unix::fs::PermissionsExt as _,
    path::{Path, PathBuf},
};

use super::*;

struct Desktop {
    root: tempfile::TempDir,
    context: SetupContext,
}

impl Desktop {
    fn new(name: &str, preferred_apps: Option<&str>) -> Self {
        let target = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target"));
        let root = tempfile::Builder::new()
            .prefix("sfe-folder-routes-")
            .tempdir_in(target)
            .expect("fixture directory");
        let config_home = root.path().join("config");
        let system = root.path().join("system");
        let context = SetupContext {
            data_home: root.path().join("data"),
            search_roots: vec![config_home.clone(), system.clone()],
            config_home,
            config_names: vec![format!("{name}-portals.conf"), "portals.conf".to_owned()],
        };
        let desktop = Self { root, context };
        desktop.write("system/xfce4/helpers.rc", "FileManager=thunar\n");
        desktop.write(
            "system/xfce4/helpers/app.sfe.Sfe.desktop",
            "[Desktop Entry]\n",
        );
        if let Some(contents) = preferred_apps {
            desktop.write("config/xfce4/helpers.rc", contents);
        }
        desktop
    }

    fn write(&self, path: &str, contents: &str) {
        let path = self.root.path().join(path);
        fs::create_dir_all(path.parent().expect("parent")).expect("fixture folder");
        fs::write(path, contents).expect("fixture file");
    }

    fn read(&self, path: &str) -> Option<String> {
        fs::read_to_string(self.root.path().join(path)).ok()
    }

    fn preferred_apps(&self) -> Option<String> {
        self.read("config/xfce4/helpers.rc")
    }

    fn take_over(&self) -> Result<(), String> {
        let executable: PathBuf = self.root.path().join("sfe");
        fs::write(&executable, b"binary").expect("executable");
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).expect("permissions");
        take_over_at(&self.context, &executable)
    }

    fn leads_to_sfe(&self) -> bool {
        lead_to_sfe_at(&self.context).expect("folder routes")
    }
}

#[test]
fn xfce_opens_folders_in_sfe_until_the_user_undoes_it() {
    let cases = [
        (None, "FileManager=app.sfe.Sfe\n", ""),
        (
            Some("WebBrowser=firefox\n\n"),
            "WebBrowser=firefox\nFileManager=app.sfe.Sfe\n\n",
            "WebBrowser=firefox\n\n",
        ),
        (
            Some("FileManager=nautilus\nWebBrowser=firefox\n[Other]\nFileManager=kept\n"),
            "WebBrowser=firefox\nFileManager=app.sfe.Sfe\n[Other]\nFileManager=kept\n",
            "WebBrowser=firefox\nFileManager=nautilus\n[Other]\nFileManager=kept\n",
        ),
    ];
    for (before, during, after) in cases {
        let desktop = Desktop::new("xfce", before);
        assert!(!desktop.leads_to_sfe());

        desktop.take_over().expect("take over");
        desktop.take_over().expect("take over again");
        assert_eq!(desktop.preferred_apps().as_deref(), Some(during));
        assert!(desktop.leads_to_sfe());

        hand_back_at(&desktop.context).expect("hand back");
        assert_eq!(desktop.preferred_apps().as_deref(), Some(after));
        assert!(!service_path(&desktop.context).exists());
        assert!(!desktop.leads_to_sfe());
    }
}

#[test]
fn undo_keeps_a_file_manager_chosen_in_xfce_since() {
    let desktop = Desktop::new("xfce", Some("FileManager=nautilus\n"));
    desktop.take_over().expect("take over");
    desktop.write("config/xfce4/helpers.rc", "FileManager=pcmanfm\n");
    assert!(!desktop.leads_to_sfe());

    hand_back_at(&desktop.context).expect("hand back");
    assert_eq!(
        desktop.preferred_apps().as_deref(),
        Some("FileManager=pcmanfm\n")
    );
}

#[test]
fn other_desktops_only_get_the_show_in_folder_service() {
    let desktop = Desktop::new("gnome", None);
    desktop.take_over().expect("take over");
    assert_eq!(desktop.preferred_apps(), None);
    assert!(desktop.leads_to_sfe());
    let service = fs::read_to_string(service_path(&desktop.context)).expect("service");
    let executable = fs::canonicalize(desktop.root.path().join("sfe")).expect("executable");
    assert!(service.contains(&format!("Exec={} ", executable.display())));
}

#[test]
fn another_show_in_folder_provider_of_the_user_is_left_alone() {
    let desktop = Desktop::new("xfce", Some("WebBrowser=firefox\n"));
    let other = "[D-BUS Service]\nName=org.freedesktop.FileManager1\nExec=/usr/bin/other\n";
    desktop.write("data/dbus-1/services/other.service", other);

    assert!(desktop.take_over().is_err());
    assert_eq!(
        desktop
            .read("data/dbus-1/services/other.service")
            .as_deref(),
        Some(other)
    );
    assert_eq!(
        desktop.preferred_apps().as_deref(),
        Some("WebBrowser=firefox\n")
    );
}
