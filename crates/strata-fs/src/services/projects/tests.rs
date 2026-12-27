// SPDX-License-Identifier: MIT

use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
    time::{Duration, SystemTime},
};

use super::*;

fn uri(path: &Path) -> String {
    target_for(&Location::local(path)).expect("local target")
}

fn project(name: &str) -> Project {
    Project::new(name.to_owned(), "blue".to_owned(), "folder".to_owned())
}

fn folder(path: &Path) -> Item {
    Item::for_location(&Location::local(path), true).expect("folder item")
}

#[test]
fn projects_survive_a_round_trip_with_fields_from_a_newer_version() {
    let directory = tempfile::tempdir().expect("directory");
    let path = directory.path().join("sfe/projects.json");
    assert!(store::read(&path).expect("no file yet").is_empty());

    let mut saved = project("Site");
    saved.add(folder(directory.path()));
    saved.notes = "Ship on Friday".to_owned();
    saved
        .other
        .insert("due".to_owned(), serde_json::json!("2030-01-01"));
    let expected = saved.clone();
    store::edit(&path, move |projects| projects.push(saved)).expect("save");
    assert_eq!(store::read(&path).expect("read"), [expected]);
}

#[test]
fn a_damaged_or_newer_file_is_never_overwritten() {
    let directory = tempfile::tempdir().expect("directory");
    let path = directory.path().join("projects.json");
    for contents in ["{ not json", r#"{"version": 99, "projects": []}"#] {
        fs::write(&path, contents).expect("write");
        assert!(store::edit(&path, |projects| projects.push(project("New"))).is_err());
        assert_eq!(fs::read_to_string(&path).expect("read"), contents);
    }
}

#[test]
fn an_item_is_added_once_and_addresses_with_passwords_are_refused() {
    let mut project = project("Site");
    assert!(project.add(folder(Path::new("/srv/site"))));
    assert!(!project.add(folder(Path::new("/srv/site"))));
    assert_eq!(project.items.len(), 1);
    assert!(Item::for_location(&Location::uri("sftp://me:secret@host/site"), true).is_none());
    assert!(Item::for_location(&Location::uri("sftp://host/site"), true).is_some());
    assert!(
        Item::for_location(&Location::uri("recent:///"), true).is_none(),
        "a gathered listing is not a folder"
    );
}

#[test]
fn names_that_are_not_text_still_point_at_their_file() {
    use std::os::unix::ffi::OsStringExt;
    let path = PathBuf::from(std::ffi::OsString::from_vec(b"/srv/caf\xe9 %20".to_vec()));
    assert_eq!(folder(&path).path(), Some(path));
}

#[test]
fn locating_a_moved_folder_fixes_everything_inside_it() {
    let mut project = project("Site");
    project.add(folder(Path::new("/old/site")));
    project.add(folder(Path::new("/old/site-notes")));
    project
        .add(Item::for_location(&Location::local("/old/site/plan.txt"), false).expect("file item"));
    project.add(Item::link("https://example.com/old/site".to_owned(), None));
    project.rules.push(Rule {
        from: uri(Path::new("/downloads")),
        to: uri(Path::new("/old/site/invoices")),
        ..Rule::default()
    });
    project.relocate(&Location::local("/old/site"), &Location::local("/new"));
    let paths: Vec<_> = project.items.iter().map(Item::path).collect();
    assert_eq!(
        paths,
        [
            Some(PathBuf::from("/new")),
            Some(PathBuf::from("/old/site-notes")),
            Some(PathBuf::from("/new/plan.txt")),
            None,
        ]
    );
    assert_eq!(project.items[3].target, "https://example.com/old/site");
    assert_eq!(project.rules[0].source(), Some("/downloads".into()));
    assert_eq!(project.rules[0].destination(), Some("/new/invoices".into()));
}

#[test]
fn typed_links_become_addresses_that_only_open() {
    for (typed, opened) in [
        ("example.com/docs", Some("https://example.com/docs")),
        (" https://example.com ", Some("https://example.com")),
        ("mailto:team@example.com", Some("mailto:team@example.com")),
        ("obsidian://open?vault=a", Some("obsidian://open?vault=a")),
        ("notes", None),
        ("two words.com", None),
        ("", None),
        ("file:///etc/passwd", None),
        ("javascript://example.com/%0Aalert(1)", None),
        ("https://me:secret@example.com", None),
    ] {
        assert_eq!(parse_link(typed).as_deref(), opened, "{typed}");
    }
}

#[test]
fn an_action_of_a_project_shows_only_inside_its_folders() {
    let mut site = project("Site");
    site.add(folder(Path::new("/srv/site")));
    site.actions.push(ActionLink {
        id: "serve".to_owned(),
        on_open: false,
    });
    let projects = [site, project("Other")];
    for (action, folder, elsewhere) in [
        ("serve", Some("/srv/site/src"), false),
        ("serve", Some("/srv/site"), false),
        ("serve", Some("/srv/site-old"), true),
        ("serve", None, true),
        ("resize", Some("/srv"), false),
    ] {
        assert_eq!(
            action_belongs_elsewhere(&projects, action, folder.map(Path::new)),
            elsewhere,
            "{action} in {folder:?}"
        );
    }
}

#[test]
fn a_rule_lists_finished_files_of_its_types_and_leaves_the_rest() {
    let directory = tempfile::tempdir().expect("directory");
    let source = directory.path().join("Downloads");
    let destination = directory.path().join("Invoices");
    fs::create_dir_all(source.join("folder.pdf")).expect("folder");
    for name in [
        "March INVOICE.PDF",
        "invoice.docx",
        "invoice.txt",
        "holiday.pdf",
        ".invoice.pdf",
        "invoice-half.pdf",
        "invoice-half.pdf.part",
        "invoice.pdf.crdownload",
    ] {
        fs::write(source.join(name), name).expect("file");
    }
    std::os::unix::fs::symlink("holiday.pdf", source.join("invoice link.pdf")).expect("link");
    let mut rule = Rule {
        from: uri(&source),
        to: uri(&destination),
        extensions: parse_extensions("pdf, .DOCX; *.pdf"),
        name_contains: "invoice".to_owned(),
    };
    assert_eq!(rule.extensions, ["pdf", "docx"]);
    let names = |rule: &Rule| {
        rule.waiting()
            .expect("readable folder")
            .into_iter()
            .map(|file| file.path.file_name().expect("name").to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(names(&rule), ["March INVOICE.PDF", "invoice.docx"]);
    assert_eq!(
        fs::read_dir(&source).expect("source").count(),
        10,
        "nothing moved"
    );

    rule.to = rule.from.clone();
    assert!(names(&rule).is_empty(), "a folder never feeds itself");
    rule.from = uri(&directory.path().join("gone"));
    assert!(rule.waiting().is_err());
}

#[test]
fn recent_files_are_the_newest_first_without_generated_folders() {
    let directory = tempfile::tempdir().expect("directory");
    let root = directory.path().join("site");
    for (name, age) in [
        ("old.txt", 300),
        ("src/new.rs", 10),
        ("middle.txt", 100),
        ("node_modules/pkg/index.js", 1),
        (".cache/state", 1),
    ] {
        let path = root.join(name);
        fs::create_dir_all(path.parent().expect("parent")).expect("folder");
        let file = fs::File::create(&path).expect("file");
        file.set_modified(SystemTime::now() - Duration::from_secs(age))
            .expect("time");
    }
    let nested = root.join("src");
    let found = recent_files(&[root.clone(), nested], 2, &AtomicBool::new(false));
    let paths: Vec<_> = found.iter().map(|file| file.path.as_path()).collect();
    assert_eq!(paths, [root.join("src/new.rs"), root.join("middle.txt")]);
    assert!(recent_files(&[root], 2, &AtomicBool::new(true)).is_empty());
}

fn stages(names: &[&str]) -> Vec<Stage> {
    let named = |name: &&str| Stage {
        name: (*name).to_owned(),
        ..Stage::default()
    };
    names.iter().map(named).collect()
}

#[test]
fn stages_without_a_name_are_left_out_within_limits() {
    let clean = |names: &[&str]| clean_stages(stages(names));
    assert_eq!(
        clean(&["Idea", "", "  Build ", " "]),
        Some(stages(&["Idea", "Build"]))
    );
    assert_eq!(clean(&["", " "]), Some(Vec::new()), "none are wanted");
    assert_eq!(clean(&["Only one", ""]), None);
    assert_eq!(clean(&["a", "b", "c", "d", "e", "f", "g", "h"]), None);
}

#[test]
fn a_stage_keeps_its_colour_in_the_saved_file() {
    let mut project = Project::default();
    let mut coloured = stages(&["Idea", "Build"]);
    coloured[1].colour = "green".to_owned();
    project.set_stages(coloured.clone());
    let saved = serde_json::to_string(&project).expect("saved");
    let read: Project = serde_json::from_str(&saved).expect("read");
    assert_eq!(read.staged(), coloured);

    let older = r#"{"stages": ["Idea", "Build"], "stage": 1}"#;
    let older: Project = serde_json::from_str(older).expect("an older file");
    assert_eq!(older.staged(), stages(&["Idea", "Build"]));
}

#[test]
fn renaming_other_stages_keeps_the_current_one() {
    let mut project = Project::default();
    project.set_stages(stages(&["Idea", "Build", "Test"]));
    project.stage = 2;
    project.set_stages(stages(&["Idea", "Test", "Ship"]));
    assert_eq!(project.stage, 1);
    project.stage = 2;
    project.set_stages(stages(&["Plan", "Do"]));
    assert_eq!(project.stage, 1, "never past the last one");
}
