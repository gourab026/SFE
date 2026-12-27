// SPDX-License-Identifier: MIT

use super::*;
use crate::services::image_rotation::Turn;

fn pictures() -> Vec<Location> {
    ["a.jpg", "b.png"]
        .map(|name| Location::local(format!("/fixture/{name}")))
        .into()
}

#[test]
fn undo_waits_for_a_rotation_and_then_turns_back_only_what_was_turned() {
    let _serial = crate::test_support::ASYNC_MAIN_CONTEXT_DEFAULT
        .lock()
        .expect("the async test lock should not be poisoned");
    let browser = operating_browser();
    browser
        .rename(fixture_entry("/fixture/old.txt"), "new.txt".to_owned())
        .expect("rename starts");
    let turned = pictures()[..1].to_vec();

    let generation = browser
        .begin_rotation(pictures(), Turn::Right)
        .expect("a rotation");
    assert!(
        browser.pending_undo_rename().is_none(),
        "not the older step"
    );
    assert!(browser.replay_rotation(false).is_none(), "still running");
    browser.finish_rotation(generation, &turned);

    let undo = browser.replay_rotation(false).expect("undo");
    assert_eq!((&undo.pictures, undo.turn), (&turned, Turn::Left));
    browser.finish_rotation_replay(&undo, turned.clone());
    assert!(browser.pending_undo_rename().is_some(), "the older step");

    let redo = browser.replay_rotation(true).expect("redo");
    assert_eq!((&redo.pictures, redo.turn), (&turned, Turn::Right));
    browser.finish_rotation_replay(&redo, turned);
    assert_eq!(
        browser.replay_rotation(false).expect("undo again").turn,
        Turn::Left
    );
}

#[test]
fn a_rotation_that_turned_nothing_leaves_no_step() {
    let browser = operating_browser();
    PENDING_UNDO.with(|pending| *pending.borrow_mut() = UndoState::default());
    let generation = browser
        .begin_rotation(pictures(), Turn::Left)
        .expect("a rotation");
    browser.finish_rotation(generation, &[]);
    assert_eq!(pending_undo_entry(), None);
}
