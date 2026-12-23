// SPDX-License-Identifier: MIT

use super::*;

/// The turns that `moves`, each `gap` after the one before, lead to.
fn turns(moves: &[(f64, f64)], gap: Duration, at_edge: bool) -> Vec<Turn> {
    let (mut swipe, mut now) = (Swipe::default(), Instant::now());
    moves
        .iter()
        .filter_map(|&movement| {
            now += gap;
            swipe.add(movement, 100.0, now, |_| at_edge)
        })
        .collect()
}

#[test]
fn a_swipe_turns_once_and_only_when_it_is_sideways_long_and_at_the_edge() {
    let step = Duration::from_millis(10);
    let left = [(-40.0, 5.0); 10];
    let right = [(40.0, -5.0); 10];
    assert_eq!(turns(&left, step, true), [Turn::Back]);
    assert_eq!(turns(&right, step, true), [Turn::Forward]);
    assert_eq!(turns(&left, step, false), [], "something still scrolls");
    assert_eq!(turns(&left[..2], step, true), [], "too short");
    assert_eq!(turns(&[(-40.0, 30.0); 10], step, true), [], "mostly down");
    assert_eq!(
        turns(&left, PAUSE * 2, true),
        [],
        "separate short movements do not add up"
    );
}

#[test]
fn reaching_the_edge_during_a_swipe_does_not_turn() {
    let (mut swipe, now) = (Swipe::default(), Instant::now());
    let mut answers = [false, true, true].into_iter();
    for _ in 0..3 {
        let turn = swipe.add((-90.0, 0.0), 100.0, now, |_| answers.next().unwrap_or(true));
        assert_eq!(turn, None);
    }
}
