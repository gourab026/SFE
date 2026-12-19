// SPDX-License-Identifier: MIT

use super::{page, *};
use crate::services::projects::{ActionLink, Rule, target_for};

fn project(id: &str, name: &str) -> Project {
    Project {
        id: id.to_owned(),
        name: name.to_owned(),
        ..Project::default()
    }
}

fn saved(revision: u64, projects: Vec<Project>) {
    adopt(Snapshot { revision, projects });
}

#[test]
fn an_older_answer_never_replaces_a_newer_list() {
    let calls = Rc::new(Cell::new(0));
    let counted = calls.clone();
    let watch = connect_changed(move || counted.set(counted.get() + 1));
    saved(2, vec![project("a", "New name")]);
    saved(1, vec![project("a", "Old name")]);
    assert_eq!(find("a").expect("project").name, "New name");
    assert_eq!(calls.get(), 1, "only the newer list is announced");
    drop(watch);
    saved(3, Vec::new());
    assert_eq!(calls.get(), 1, "a dropped watch hears nothing");
}

#[test]
fn projects_are_found_by_any_part_of_their_name() {
    saved(1, vec![project("a", "Café site"), project("b", "Taxes")]);
    let names = |query| -> Vec<String> {
        matching(query)
            .into_iter()
            .map(|project| project.name)
            .collect()
    };
    assert_eq!(names("SITE"), ["Café site"]);
    assert_eq!(names("ax"), ["Taxes"]);
    assert!(names("  ").is_empty());
}

#[test]
fn a_project_action_is_offered_inside_the_project_and_on_its_folder() {
    let mut owner = project("a", "Site");
    owner.add(Item::for_location(&Location::local("/srv/site"), true).expect("folder"));
    owner.actions.push(ActionLink {
        id: "start".to_owned(),
        on_open: false,
    });
    saved(1, vec![owner]);
    let site = [PathBuf::from("/srv/site")];
    assert!(offers_action("start", Path::new("/srv/site/src"), &[]));
    assert!(offers_action("start", Path::new("/srv"), &site));
    assert!(!offers_action("start", Path::new("/srv"), &[]));
    assert!(offers_action("unowned", Path::new("/srv"), &[]));
}

#[test]
fn a_rule_reads_as_one_sentence() {
    let uri = |path| target_for(&Location::local(path)).expect("folder");
    let rule = |extensions: &[&str], name: &str| Rule {
        from: uri("/home/me/Downloads"),
        to: uri("/work/Invoices"),
        extensions: extensions.iter().map(ToString::to_string).collect(),
        name_contains: name.to_owned(),
    };
    for (rule, text) in [
        (rule(&[], ""), "All files in Downloads go to Invoices"),
        (rule(&["pdf"], ""), "PDF files in Downloads go to Invoices"),
        (
            rule(&[], "bill"),
            "Files named “bill” in Downloads go to Invoices",
        ),
        (
            rule(&["pdf"], "bill"),
            "PDF files named “bill” in Downloads go to Invoices",
        ),
    ] {
        assert_eq!(page::rule_text(&rule), text);
    }
}

#[test]
fn the_git_status_is_read_from_the_add_on_badge() {
    for (description, status) in [
        ("git: main, 2 changes", Some("main, 2 changes")),
        ("cloud: synced; git: main", Some("main")),
        ("cloud: synced", None),
    ] {
        assert_eq!(page::git_status(description), status);
    }
}
