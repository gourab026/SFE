// SPDX-License-Identifier: MIT

use std::{os::unix::fs::symlink, process::Command, time::SystemTime};

use super::super::{Kind, Report, Roots, scan, still_safe};
use super::*;

struct Home {
    directory: tempfile::TempDir,
}

impl Home {
    fn new() -> Self {
        Self {
            directory: tempfile::tempdir().expect("home"),
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        fs::canonicalize(self.directory.path())
            .expect("home")
            .join(name)
    }

    /// Writes empty `markers` and one file large enough for its folder to be listed.
    fn project(&self, folder: &str, large: &str, markers: &[&str]) -> PathBuf {
        let folder = self.path(folder);
        for marker in markers {
            write(&folder.join(marker), 1);
        }
        write(&folder.join(large), 2 << 20);
        folder
    }

    fn scan(&self) -> Report {
        let home = self.directory.path().to_path_buf();
        let roots = Roots {
            cache: home.join(".cache"),
            downloads: None,
            trash: home.join(".local/share/Trash/files"),
            keep: Vec::new(),
            home,
        };
        scan(
            &roots,
            SystemTime::now(),
            &AtomicBool::new(false),
            &mut |_| {},
        )
        .expect("report")
    }

    fn offered(&self) -> Vec<PathBuf> {
        let mut offered: Vec<_> = self
            .scan()
            .of(Kind::ProjectFolder)
            .map(|item| item.path.clone())
            .collect();
        offered.sort();
        offered
    }
}

fn write(path: &Path, bytes: usize) {
    fs::create_dir_all(path.parent().expect("parent")).expect("parent");
    fs::write(path, vec![7u8; bytes]).expect("file");
}

fn git(top: &Path, arguments: &[&str]) {
    let output = Command::new("git")
        .args(["-c", "user.name=Test", "-c", "user.email=t@example.invalid"])
        .args(["-c", "commit.gpgsign=false", "-C"])
        .arg(top)
        .args(arguments)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .expect("git");
    assert!(output.status.success(), "git {arguments:?}: {output:?}");
}

#[test]
fn folders_a_tool_makes_again_are_offered_with_their_project() {
    for (large, markers) in [
        ("node_modules/a.js", &["package.json", "yarn.lock"][..]),
        (
            "node_modules/a.js",
            &["package.json", "node_modules/.package-lock.json"],
        ),
        ("target/a.rlib", &["Cargo.toml", "target/CACHEDIR.TAG"]),
        ("target/a.jar", &["pom.xml", "target/classes/A.class"]),
        (".venv/a.so", &["pyproject.toml", ".venv/pyvenv.cfg"]),
        ("__pycache__/a.pyc", &["main.py"]),
        (".gradle/a.bin", &["build.gradle.kts"]),
        (".next/a.js", &["package.json", ".next/BUILD_ID"]),
        ("build/a.jar", &["build.gradle", "build/libs/x"]),
        ("build/a.o", &["CMakeLists.txt", "build/CMakeCache.txt"]),
    ] {
        let home = Home::new();
        let project = home.project("code/shop", large, markers);
        let folder = project.join(large.split('/').next().expect("folder"));

        let report = home.scan();
        let items: Vec<_> = report.of(Kind::ProjectFolder).collect();

        assert_eq!(items.len(), 1, "{large} {markers:?}");
        assert_eq!(items[0].path, folder);
        assert_eq!(items[0].project.as_deref(), Some(project.as_path()));
        assert!(items[0].size >= 2 << 20);
    }
}

#[test]
fn a_name_without_proof_is_never_offered() {
    let home = Home::new();
    home.project("plain", "node_modules/a.js", &[]);
    home.project("app", "node_modules/a.js", &["package.json"]);
    home.project("notes", "target/a.bin", &["Cargo.toml"]);
    home.project("python", ".venv/a.so", &["pyproject.toml"]);
    home.project("music", "build/a.wav", &["readme.txt"]);
    home.project("website", "dist/a.js", &["package.json"]);
    assert_eq!(home.offered(), Vec::<PathBuf>::new());
}

#[test]
fn installed_software_links_and_what_is_inside_a_match_are_not_searched() {
    let home = Home::new();
    let markers = &["package.json", "yarn.lock"];
    home.project(".vscode/extensions/x", "node_modules/a.js", markers);
    home.project("snap/x", "node_modules/a.js", markers);
    let shop = home.project("shop", "node_modules/a.js", markers);
    home.project("shop/node_modules/inner", "node_modules/a.js", markers);
    symlink(&shop, home.path("linked-project")).expect("link");
    let other = home.project("other", "elsewhere/a.js", markers);
    symlink(other.join("elsewhere"), other.join("node_modules")).expect("link");
    assert_eq!(home.offered(), [shop.join("node_modules")]);
}

#[test]
fn git_decides_about_shared_names_and_protects_tracked_files() {
    let home = Home::new();
    let site = home.project("site", "dist/a.js", &["package.json", "yarn.lock"]);
    write(&site.join("node_modules/a.js"), 2 << 20);
    git(&site, &["init", "-q"]);
    assert_eq!(
        home.offered(),
        [site.join("node_modules")],
        "`dist` may be hand-made until Git ignores it"
    );

    fs::write(site.join(".gitignore"), "dist/\n").expect("ignore");
    assert_eq!(
        home.offered(),
        [site.join("dist"), site.join("node_modules")]
    );

    git(&site, &["add", "-f", "dist/a.js", "node_modules/a.js"]);
    assert_eq!(home.offered(), Vec::<PathBuf>::new());
}

#[test]
fn a_repository_inside_keeps_the_folder_out() {
    let home = Home::new();
    let project = home.project(
        "tool",
        ".venv/a.so",
        &["pyproject.toml", ".venv/pyvenv.cfg"],
    );
    assert_eq!(home.offered(), [project.join(".venv")]);
    write(&project.join(".venv/src/mine/.git/HEAD"), 1);
    assert_eq!(home.offered(), Vec::<PathBuf>::new());
}

#[test]
fn a_folder_that_lost_its_proof_since_the_search_is_left_alone() {
    let home = Home::new();
    let markers = &["package.json", "yarn.lock"];
    let kept = home.project("kept", "node_modules/a.js", markers);
    let unproven = home.project("unproven", "node_modules/a.js", markers);
    let tracked = home.project("tracked", "node_modules/a.js", markers);
    let report = home.scan();
    fs::remove_file(unproven.join("yarn.lock")).expect("marker");
    git(&tracked, &["init", "-q"]);
    git(&tracked, &["add", "-f", "node_modules/a.js"]);

    let chosen = [&kept, &unproven, &tracked].map(|project| project.join("node_modules"));
    let (safe, dropped) = still_safe(&report.items, &chosen);

    assert_eq!(safe, [kept.join("node_modules")]);
    assert!(dropped);
}
