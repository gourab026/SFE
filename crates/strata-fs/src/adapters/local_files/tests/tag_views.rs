// SPDX-License-Identifier: MIT

use super::*;
use crate::services::file_tags::{self, ColourSet, TagColour, index};

fn red() -> ColourSet {
    ColourSet::from_tags(&["Red"])
}

#[test]
fn a_colour_listing_shows_items_that_still_have_it_and_forgets_the_rest() {
    let _shared = index::TEST_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    index::use_file(None);
    let root = FixtureDir::new("tag-view");
    let kept = root.write("kept.txt", b"red");
    let faded = root.write("faded.txt", b"was red");
    let gone = root.path().join("gone.txt");
    if file_tags::write(&kept, &["Red".into(), "work".into()]).is_err() {
        root.remove();
        return;
    }
    file_tags::write(&faded, &["Blue".into()]).expect("faded tags");
    for path in [&kept, &faded, &gone] {
        index::record(path, red());
    }

    let location = Location::tag_view("red").expect("red listing");
    let events = run_enumerate(directory_request(location));
    let listed: Vec<_> = batched_entries(&events)
        .into_iter()
        .map(|entry| entry.location)
        .collect();
    assert_eq!(listed, [Location::local(&kept)]);
    assert!(events.iter().any(|event| matches!(
        event,
        DirectoryEvent::Finished {
            truncated: false,
            ..
        }
    )));
    assert_eq!(index::paths(TagColour::Red), std::slice::from_ref(&kept));
    assert_eq!(index::paths(TagColour::Blue), std::slice::from_ref(&faded));

    let unknown = run_enumerate(directory_request(Location::uri("tags:///teal")));
    assert_eq!(batched_entry_count(&unknown), 0);
    root.remove();
    index::use_file(None);
}
