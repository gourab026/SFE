// SPDX-License-Identifier: MIT

use super::*;

fn set(colours: &[TagColour]) -> ColourSet {
    let mut set = ColourSet::default();
    for colour in colours {
        set.insert(*colour);
    }
    set
}

#[test]
fn recording_adds_and_drops_items_per_colour() {
    let mut index = TagIndex::default();
    let plan = Path::new("/home/u/plan.txt");
    assert!(index.record(plan, set(&[TagColour::Red, TagColour::Blue])));
    assert!(!index.record(plan, set(&[TagColour::Red, TagColour::Blue])));
    assert_eq!(index.paths(TagColour::Red), [plan]);
    assert_eq!(index.in_use(), set(&[TagColour::Red, TagColour::Blue]));
    assert!(index.record(plan, set(&[TagColour::Blue])));
    assert!(index.paths(TagColour::Red).is_empty());
    assert!(index.record(plan, ColourSet::default()));
    assert!(index.in_use().is_empty());
    assert!(!index.record(Path::new("relative"), set(&[TagColour::Red])));
}

#[test]
fn each_colour_keeps_at_most_its_limit() {
    let mut index = TagIndex::default();
    for number in 0..=PER_COLOUR_LIMIT {
        index.record(
            Path::new(&format!("/items/{number}")),
            set(&[TagColour::Green]),
        );
    }
    assert_eq!(index.paths(TagColour::Green).len(), PER_COLOUR_LIMIT);
}

#[test]
fn the_file_round_trips_and_damage_reads_as_empty() {
    let mut index = TagIndex::default();
    index.record(Path::new("/a"), set(&[TagColour::Purple]));
    index.record(Path::new("/b"), set(&[TagColour::Purple, TagColour::Grey]));
    assert_eq!(TagIndex::from_json(&index.to_json()), index);
    assert_eq!(TagIndex::from_json(b"{not json"), TagIndex::default());
    let odd = TagIndex::from_json(br#"{"teal": ["/x"], "red": ["relative", "/y"]}"#);
    assert_eq!(odd.paths(TagColour::Red), [PathBuf::from("/y")]);
    assert_eq!(odd.in_use(), set(&[TagColour::Red]));
}

/// One test drives the shared store so parallel tests can't interleave.
#[test]
fn the_store_saves_only_to_its_file_and_only_after_changes() {
    let _shared = TEST_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let directory = tempfile::tempdir().expect("data folder");
    let file = directory.path().join("sfe").join("colour-tags.json");

    use_file(None);
    assert!(record(Path::new("/memory/only"), set(&[TagColour::Red])));
    save().expect("memory-only save");
    assert!(!file.exists(), "no file is written without one being named");

    use_file(Some(file.clone()));
    assert!(in_use().is_empty(), "a new file starts empty");
    assert!(record(Path::new("/kept"), set(&[TagColour::Orange])));
    save().expect("save");
    let saved = std::fs::read(&file).expect("saved list");
    assert_eq!(
        TagIndex::from_json(&saved).paths(TagColour::Orange),
        [PathBuf::from("/kept")]
    );

    std::fs::write(&file, b"{}").expect("overwrite");
    save().expect("unchanged save");
    assert_eq!(std::fs::read(&file).expect("left alone"), b"{}");

    use_file(Some(file));
    assert!(in_use().is_empty(), "the list is read back from its file");
    use_file(None);
}
