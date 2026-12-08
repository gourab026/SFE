// SPDX-License-Identifier: MIT

use crate::services::search::{IndexKey, RefreshTarget, SearchLimits, shared_index};

use super::*;

fn admits(target: &RefreshTarget, path: &str) -> bool {
    target.admits_picture(Path::new(path))
}

#[test]
fn pictures_found_by_text_stay_inside_the_search_scope_and_its_exclusions() {
    let exclusions = [
        "/home/me/Pictures/Private".to_owned(),
        "Receipts".to_owned(),
    ];
    let target = RefreshTarget::new(vec![PathBuf::from("/home/me")], false, true, &exclusions);

    assert!(admits(&target, "/home/me/Pictures/card.png"));
    assert!(
        !admits(&target, "/srv/shared/card.png"),
        "outside the roots"
    );
    assert!(
        !admits(&target, "/home/me/Pictures/Private/id.png"),
        "excluded folder"
    );
    assert!(
        !admits(&target, "/home/me/Pictures/receipts/bill.png"),
        "excluded name"
    );
    assert!(!admits(&target, "/home/me/.cache/shot.png"), "hidden");

    let showing_hidden = RefreshTarget::new(vec![PathBuf::from("/home/me")], true, true, &[]);
    assert!(admits(&showing_hidden, "/home/me/.cache/shot.png"));

    let one_folder =
        RefreshTarget::new(vec![PathBuf::from("/home/me/Pictures")], false, false, &[]);
    assert!(admits(&one_folder, "/home/me/Pictures/card.png"));
    assert!(!admits(&one_folder, "/home/me/Pictures/scans/card.png"));
}

#[test]
fn a_text_match_keeps_its_line_and_differs_from_the_plain_result() {
    let plain = SearchItem::for_test(PathBuf::from("/home/me/Pictures/card.png"), false);
    let found = plain.clone().with_text_match("Name: SHRIKANAN");
    assert_eq!(found.text_match(), Some("Name: SHRIKANAN"));
    assert_eq!(plain.text_match(), None);
    assert_ne!(plain, found);
}

#[test]
fn a_new_index_knows_its_scope_before_any_refresh() {
    let fixture = tempfile::tempdir().expect("fixture");
    let root = fixture.path().to_path_buf();
    let target = RefreshTarget::new(vec![root.clone()], false, true, &[]);
    let index = shared_index(IndexKey {
        target,
        limits: SearchLimits::default(),
    });

    assert_eq!(index.scope().roots, vec![root.clone()]);
    assert!(index.scope().admits_picture(&root.join("card.png")));
}
