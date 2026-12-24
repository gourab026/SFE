// SPDX-License-Identifier: MIT

use std::time::{Duration, Instant};

use super::{page, *};
use crate::{
    services::{
        git::{self, Tracking},
        projects::{ActionLink, Item, Rule, TypeUse, target_for},
    },
    ui::browser::BrowserView,
};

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

#[test]
fn small_types_are_added_up_only_when_that_saves_a_line() {
    let types = |count: usize| -> Vec<TypeUse> {
        (0..count)
            .map(|index| TypeUse {
                extension: format!("t{index}"),
                files: 1,
                bytes: 100 - index as u64,
            })
            .collect()
    };
    let names = |types: &[TypeUse]| -> Vec<String> {
        page::shown_types(types)
            .into_iter()
            .map(|(name, _)| name)
            .collect()
    };
    assert_eq!(names(&types(6)).last().expect("line"), ".t5");
    let shown = page::shown_types(&types(8));
    let (name, rest) = shown.last().expect("line");
    assert_eq!(
        (shown.len(), name.as_str(), rest.files),
        (6, "Other types", 3)
    );
    assert_eq!(rest.bytes, 95 + 94 + 93);
    assert_eq!(names(&[TypeUse::default()]), ["No extension"]);
}

#[test]
fn a_repository_says_what_is_left_to_do() {
    let state = |changes, conflicts, ahead, behind| {
        page::repository_state(&git::Status {
            branch: None,
            tracking: Some(Tracking { ahead, behind }),
            changes,
            conflicts,
        })
    };
    assert_eq!(state(0, 0, 0, 0), "No changes");
    assert_eq!(state(3, 0, 1, 0), "3 changes, 1 commit to push");
    assert_eq!(state(0, 1, 0, 2), "1 conflict, 2 commits to pull");
}

fn texts(widget: &gtk::Widget) -> Vec<String> {
    if let Some(label) = widget.downcast_ref::<gtk::Label>() {
        return vec![label.text().into()];
    }
    std::iter::successors(widget.first_child(), WidgetExt::next_sibling)
        .flat_map(|child| texts(&child))
        .collect()
}

fn wait_for_text(page: &gtk::Widget, text: &str) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !texts(page).iter().any(|shown| shown == text) {
        assert!(Instant::now() < deadline, "{text}: {:?}", texts(page));
        glib::MainContext::default().iteration(false);
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn the_summary_follows_the_projects_folders_and_ignores_overtaken_results() {
    crate::test_support::gtk_test(
        "ui::projects::tests::the_summary_follows_the_projects_folders_and_ignores_overtaken_results",
        || {
            let directory = tempfile::tempdir().expect("directory");
            let holding = |name: &str, files: usize| {
                let folder = directory.path().join(name);
                std::fs::create_dir(&folder).expect("folder");
                for index in 0..files {
                    std::fs::write(folder.join(format!("{index}.txt")), "x").expect("file");
                }
                let mut project = project("a", "Site");
                project.add(Item::for_location(&Location::local(&folder), true).expect("item"));
                project
            };
            let (first, second) = (holding("first", 400), holding("second", 2));
            let view = BrowserView::new(
                Rc::new(crate::adapters::LocalFileSource),
                crate::ui::browser::PeekBehavior::default(),
            );
            saved(10, vec![project("a", "Site")]);
            let page = page::build(&view, "a");
            assert!(!shown_heading(&page, "Summary"));

            saved(11, vec![first]);
            saved(12, vec![second]);
            wait_for_text(&page, "2 files, 0 folders");
            assert!(shown_heading(&page, "Summary"));

            let settled = Instant::now() + Duration::from_millis(500);
            while Instant::now() < settled {
                glib::MainContext::default().iteration(false);
                std::thread::sleep(Duration::from_millis(1));
            }
            wait_for_text(&page, "2 files, 0 folders");
        },
    );
}

/// Whether the heading `text` and everything around it is set to show.
fn shown_heading(widget: &gtk::Widget, text: &str) -> bool {
    if !widget.get_visible() {
        return false;
    }
    if let Some(label) = widget.downcast_ref::<gtk::Label>() {
        return label.text() == text;
    }
    std::iter::successors(widget.first_child(), WidgetExt::next_sibling)
        .any(|child| shown_heading(&child, text))
}
