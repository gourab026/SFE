// SPDX-License-Identifier: MIT

use super::*;

struct OneAtATime;

impl OneAtATime {
    fn new() -> Self {
        set_one_at_a_time(true);
        Self
    }
}

impl Drop for OneAtATime {
    fn drop(&mut self) {
        set_one_at_a_time(false);
    }
}

fn copy() -> (Rc<CopyControl>, PauseGate) {
    let (control, gate) = (CopyControl::new(), PauseGate::default());
    control.attach(Some(&gate));
    (control, gate)
}

#[test]
fn pausing_holds_the_copy_and_tells_its_card() {
    let (control, gate) = copy();
    let changes = Rc::new(Cell::new(0));
    let seen = changes.clone();
    control.connect_changed(move || seen.set(seen.get() + 1));

    control.pause();
    assert_eq!((control.state(), gate.is_held()), (CopyState::Paused, true));
    control.resume();
    control.resume();
    assert_eq!(
        (control.state(), gate.is_held()),
        (CopyState::Running, false)
    );
    assert_eq!(changes.get(), 2);
}

#[test]
fn copies_take_turns_in_order_and_a_paused_copy_keeps_its_turn() {
    let _turns = OneAtATime::new();
    let (first, _) = copy();
    let (second, second_gate) = copy();
    let (third, third_gate) = copy();
    assert_eq!(first.state(), CopyState::Running);
    assert!(second_gate.is_held() && third_gate.is_held());

    first.pause();
    assert_eq!(second.state(), CopyState::Waiting);

    drop(first);
    assert!(!second_gate.is_held());
    assert_eq!(third.state(), CopyState::Waiting);
    drop(second);
    assert!(!third_gate.is_held());
}

#[test]
fn a_waiting_copy_started_by_hand_does_not_let_the_next_one_in() {
    let _turns = OneAtATime::new();
    let (first, _) = copy();
    let (second, _) = copy();
    let (third, _) = copy();
    second.resume();
    drop(first);
    assert_eq!(
        (second.state(), third.state()),
        (CopyState::Running, CopyState::Waiting)
    );
}

#[test]
fn turning_turns_off_starts_every_waiting_copy() {
    let turns = OneAtATime::new();
    let (_first, _) = copy();
    let (second, _) = copy();
    let (third, _) = copy();
    drop(turns);
    assert_eq!([second.state(), third.state()], [CopyState::Running; 2]);
    assert_eq!(copy().0.state(), CopyState::Running);
}
