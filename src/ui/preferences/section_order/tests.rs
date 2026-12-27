// SPDX-License-Identifier: MIT

use super::{
    SidebarSection::{self, Devices, Own, Pinned, Projects, Tags},
    new_section_index, place_before, resolve,
};
use crate::ui::preferences::own_sections::OwnSections;

fn own(count: usize) -> OwnSections {
    let mut sections = OwnSections::default();
    for index in 0..count {
        sections.add(format!("Section {index}"));
    }
    sections
}

fn resolved(saved: &[&str], count: usize) -> Vec<SidebarSection> {
    let saved: Vec<_> = saved.iter().map(|key| (*key).to_owned()).collect();
    resolve(&saved, &own(count))
}

#[test]
fn every_section_is_listed_once_whatever_was_saved() {
    let first = [Own(1), Own(2), Pinned, Devices, Projects, Tags];
    assert_eq!(resolved(&[], 2), first, "nothing was moved yet");
    assert_eq!(
        resolved(&["tags", "own:1", "pinned", "devices", "projects"], 1),
        [Tags, Own(1), Pinned, Devices, Projects]
    );
    assert_eq!(
        resolved(&["tags", "own:9", "own:x", "music", "tags", "pinned"], 0),
        [Tags, Pinned, Devices, Projects],
        "unknown and repeated ones are dropped, missing ones added"
    );
    assert_eq!(
        resolved(&["pinned", "own:1", "devices", "projects", "tags"], 2),
        [Pinned, Own(1), Own(2), Devices, Projects, Tags],
        "a new section goes below the user's other ones"
    );
}

#[test]
fn a_section_moves_before_another_or_to_the_end() {
    let start = [Pinned, Devices, Projects, Tags];
    for (section, next, expected) in [
        (Projects, Some(Pinned), [Projects, Pinned, Devices, Tags]),
        (Pinned, Some(Tags), [Devices, Projects, Pinned, Tags]),
        (Pinned, None, [Devices, Projects, Tags, Pinned]),
        (Devices, Some(Devices), start),
    ] {
        let mut order = start.to_vec();
        place_before(&mut order, section, next);
        assert_eq!(order, expected, "{section:?} before {next:?}");
    }
}

#[test]
fn the_first_own_section_starts_above_pinned() {
    assert_eq!(new_section_index(&[Projects, Pinned, Devices]), 1);
    assert_eq!(new_section_index(&[Own(1), Projects, Pinned]), 1);
}

#[test]
fn keys_name_the_same_section_again() {
    for section in [Pinned, Devices, Projects, Tags, Own(12)] {
        assert_eq!(SidebarSection::from_key(&section.key()), Some(section));
    }
}
