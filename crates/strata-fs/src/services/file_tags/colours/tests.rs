// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn stored_tag_names_match_any_case_and_gray_spelling() {
    assert_eq!(TagColour::from_tag("red"), Some(TagColour::Red));
    assert_eq!(TagColour::from_tag("PURPLE"), Some(TagColour::Purple));
    assert_eq!(TagColour::from_tag("Gray"), Some(TagColour::Grey));
    assert_eq!(TagColour::from_tag("Reddish"), None);
    for colour in TagColour::ALL {
        assert_eq!(TagColour::from_id(colour.id()), Some(colour));
        assert_eq!(TagColour::from_tag(colour.name()), Some(colour));
    }
}

#[test]
fn colour_sets_list_colours_in_menu_order() {
    let set = ColourSet::from_tags(&["work", "grey", "Red", "blue"]);
    assert_eq!(
        set.iter().collect::<Vec<_>>(),
        [TagColour::Red, TagColour::Blue, TagColour::Grey]
    );
    assert!(ColourSet::from_tags(&["work"]).is_empty());
}

#[test]
fn toggling_a_colour_keeps_other_tags_and_drops_every_spelling() {
    let tags: Vec<String> = ["work", "red", "Blue", "RED"].map(String::from).into();
    assert_eq!(with_colour(&tags, TagColour::Red, false), ["work", "Blue"]);
    assert_eq!(
        with_colour(&tags, TagColour::Green, true),
        ["work", "red", "Blue", "RED", "Green"]
    );
    assert_eq!(
        with_colour(&tags, TagColour::Red, true),
        ["work", "Blue", "Red"]
    );
}

#[test]
fn colours_round_trip_on_disk_beside_typed_tags() {
    let directory = tempfile::tempdir().expect("tag directory");
    let path = directory.path().join("report.pdf");
    std::fs::write(&path, b"x").expect("file");
    match write(&path, &["work".into()]) {
        Ok(()) => {}
        Err(TagError::Unsupported) => return,
        Err(error) => panic!("{error:?}"),
    }
    let colours = set_colour(&path, TagColour::Green, true).expect("add green");
    assert_eq!(colours.iter().collect::<Vec<_>>(), [TagColour::Green]);
    assert_eq!(read_colours(&path).expect("read"), colours);
    assert_eq!(read(&path).expect("tags"), ["work", "Green"]);
    assert!(
        set_colour(&path, TagColour::Green, false)
            .expect("remove")
            .is_empty()
    );
    assert_eq!(read(&path).expect("tags"), ["work"]);
}

#[test]
fn links_report_no_colours_and_are_never_followed() {
    let directory = tempfile::tempdir().expect("tag directory");
    let target = directory.path().join("target");
    std::fs::write(&target, b"x").expect("file");
    if write(&target, &["Red".into()]).is_err() {
        return;
    }
    let link = directory.path().join("link");
    std::os::unix::fs::symlink(&target, &link).expect("link");
    assert!(read_colours(&link).map_or(true, ColourSet::is_empty));
    assert!(matches!(
        set_colour(&link, TagColour::Blue, true),
        Err(TagError::NotAFileOrFolder)
    ));
    assert!(read_colours(&directory.path().join("missing")).is_err());
}

#[test]
fn colour_listings_use_the_same_ids_and_names() {
    let listed: Vec<(&str, &str)> = strata_core::model::TAG_VIEWS.to_vec();
    let colours: Vec<(&str, &str)> = TagColour::ALL
        .iter()
        .map(|colour| (colour.id(), colour.name()))
        .collect();
    assert_eq!(listed, colours);
}
