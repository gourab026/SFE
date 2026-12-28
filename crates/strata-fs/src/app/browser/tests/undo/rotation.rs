// SPDX-License-Identifier: MIT

use super::*;
use crate::app::browser::undo::RememberedPress;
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
    assert_eq!(browser.finish_rotation(generation, &turned), None);

    let undo = browser.replay_rotation(false).expect("undo");
    assert_eq!((&undo.pictures, undo.turn), (&turned, Turn::Left));
    assert_eq!(browser.finish_rotation_replay(&undo, turned.clone()), None);
    assert!(browser.pending_undo_rename().is_some(), "the older step");

    let redo = browser.replay_rotation(true).expect("redo");
    assert_eq!((&redo.pictures, redo.turn), (&turned, Turn::Right));
    assert_eq!(browser.finish_rotation_replay(&redo, turned), None);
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
    assert_eq!(browser.finish_rotation(generation, &[]), None);
    assert_eq!(pending_undo_entry(), None);
}

fn rotating_browser() -> Rc<Browser> {
    let browser = operating_browser();
    PENDING_UNDO.with(|pending| *pending.borrow_mut() = UndoState::default());
    browser
}

fn rotate(browser: &Browser, turn: Turn) {
    let generation = browser.begin_rotation(pictures(), turn).expect("rotation");
    assert_eq!(browser.finish_rotation(generation, &pictures()), None);
}

#[test]
fn undo_pressed_while_a_picture_is_turned_back_undoes_the_next_change_afterwards() {
    let browser = rotating_browser();
    rotate(&browser, Turn::Right);
    rotate(&browser, Turn::Right);

    let first = browser.replay_rotation(false).expect("undo");
    // A held key counts once.
    assert!(browser.remember_replay(false) && browser.remember_replay(false));
    assert_eq!(
        browser.finish_rotation_replay(&first, pictures()),
        Some(RememberedPress::Undo)
    );
    let second = browser.replay_rotation(false).expect("undo again");
    assert!(!browser.remember_replay(false), "nothing older to undo");
    assert_eq!(browser.finish_rotation_replay(&second, pictures()), None);

    let first = browser.replay_rotation(true).expect("redo");
    assert!(browser.remember_replay(true));
    assert_eq!(
        browser.finish_rotation_replay(&first, pictures()),
        Some(RememberedPress::Redo)
    );
}

#[test]
fn a_press_in_the_other_direction_means_the_rotation_that_runs() {
    let browser = rotating_browser();
    rotate(&browser, Turn::Right);
    rotate(&browser, Turn::Left);
    let undone = browser.replay_rotation(false).expect("undo");
    assert_eq!(browser.finish_rotation_replay(&undone, pictures()), None);

    let running = browser.replay_rotation(false).expect("undo again");
    assert!(browser.remember_replay(true));
    assert_eq!(
        browser.finish_rotation_replay(&running, pictures()),
        Some(RememberedPress::Redo)
    );
    let redo = browser.replay_rotation(true).expect("redo");
    assert_eq!(redo.turn, Turn::Right, "not the older redo step");
    assert!(browser.remember_replay(false));
    assert_eq!(
        browser.finish_rotation_replay(&redo, pictures()),
        Some(RememberedPress::Undo)
    );
}

#[test]
fn undo_pressed_during_a_new_rotation_takes_back_that_rotation_or_nothing() {
    for (turned, expected) in [
        (pictures(), Some(RememberedPress::Undo)),
        (pictures()[..1].to_vec(), None),
        (Vec::new(), None),
    ] {
        let browser = rotating_browser();
        rotate(&browser, Turn::Left);
        let generation = browser
            .begin_rotation(pictures(), Turn::Right)
            .expect("rotation");
        assert!(browser.remember_replay(false));
        assert_eq!(browser.finish_rotation(generation, &turned), expected);
        assert!(!browser.remember_replay(false), "no rotation runs");
    }
}

#[test]
fn a_change_made_during_a_rotation_is_never_undone_by_an_earlier_press() {
    let browser = rotating_browser();
    rotate(&browser, Turn::Right);
    rotate(&browser, Turn::Right);
    let running = browser.replay_rotation(false).expect("undo");
    assert!(browser.remember_replay(false));
    push_pending_undo(UndoEntry::Copy(vec![Location::local("/fixture/new")]));
    assert!(!browser.remember_replay(false), "Undo now means the copy");
    assert_eq!(browser.finish_rotation_replay(&running, pictures()), None);
}
