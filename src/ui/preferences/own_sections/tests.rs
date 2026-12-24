// SPDX-License-Identifier: MIT

use super::{NAME_LIMIT, OwnSections, section_name};

fn uri(name: &str) -> String {
    format!("file:///pinned/{name}")
}

fn names(sections: &OwnSections) -> Vec<&str> {
    sections
        .0
        .iter()
        .map(|section| section.name.as_str())
        .collect()
}

fn three() -> (OwnSections, [u32; 3]) {
    let mut sections = OwnSections::default();
    let ids = ["Work", "Family", "Music"].map(|name| sections.add(name.to_owned()));
    (sections, ids)
}

#[test]
fn a_heading_is_one_trimmed_line_of_limited_length() {
    assert_eq!(
        section_name("  Client\n files "),
        Some("Client files".into())
    );
    assert_eq!(section_name(" \t\n"), None);
    let long = section_name(&"ä".repeat(NAME_LIMIT + 5)).expect("a long name");
    assert_eq!(long.chars().count(), NAME_LIMIT);
}

#[test]
fn a_folder_is_listed_in_one_section_at_a_time() {
    let (mut sections, [work, family, _]) = three();
    assert!(sections.file_under(Some(work), &[uri("photos"), uri("school")]));
    assert!(sections.file_under(Some(family), &[uri("photos")]));
    assert_eq!(sections.section_of(&uri("photos")), Some(family));
    assert_eq!(sections.section_of(&uri("school")), Some(work));
    assert!(
        !sections.file_under(Some(family), &[uri("photos")]),
        "filing it where it is changes nothing"
    );
    assert!(sections.file_under(None, &[uri("photos")]));
    assert_eq!(sections.section_of(&uri("photos")), None);
}

#[test]
fn removing_a_section_returns_its_folders_to_pinned_and_keeps_the_others() {
    let (mut sections, [work, family, _]) = three();
    sections.file_under(Some(work), &[uri("invoices")]);
    sections.file_under(Some(family), &[uri("photos")]);
    assert!(sections.remove(work));
    assert_eq!(sections.section_of(&uri("invoices")), None);
    assert_eq!(sections.section_of(&uri("photos")), Some(family));
    assert_eq!(names(&sections), ["Family", "Music"]);
}

#[test]
fn sections_move_by_step_and_to_a_dropped_place() {
    let (mut sections, [work, _, music]) = three();
    assert!(!sections.move_by_one(work, false), "already the first");
    assert!(!sections.move_by_one(music, true), "already the last");
    assert!(sections.move_by_one(work, true));
    assert_eq!(names(&sections), ["Family", "Work", "Music"]);
    assert!(sections.move_to(music, 0));
    assert_eq!(names(&sections), ["Music", "Family", "Work"]);
    assert!(sections.move_to(music, 3));
    assert_eq!(names(&sections), ["Family", "Work", "Music"]);
    assert!(!sections.move_to(music, 3), "dropped where it already is");
}

#[test]
fn a_new_section_never_reuses_an_id_in_use() {
    let (mut sections, [work, _, music]) = three();
    sections.remove(work);
    let added = sections.add("Later".to_owned());
    assert!(added != music && sections.0.iter().filter(|own| own.id == added).count() == 1);
}
