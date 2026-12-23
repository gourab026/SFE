// SPDX-License-Identifier: MIT

use super::*;

const NAMES: [&str; 6] = ["Aaron", "apple", "Avocado", "banana", "Émile", "beach day"];

fn target(typed: &str, current: Option<usize>) -> Option<usize> {
    jump_target(typed, NAMES.iter().copied(), current)
}

#[test]
fn letters_lead_to_the_next_name_that_starts_with_them() {
    for (typed, current, expected) in [
        ("b", None, Some(3)),
        ("a", Some(0), Some(1)),
        ("A", Some(2), Some(0)),
        ("ap", Some(1), Some(1)),
        ("AV", Some(1), Some(2)),
        ("é", Some(0), Some(4)),
        ("beach d", Some(3), Some(5)),
        ("nan", Some(0), None),
        ("z", Some(0), None),
        ("", Some(0), None),
    ] {
        assert_eq!(
            target(typed, current),
            expected,
            "{typed:?} from {current:?}"
        );
    }
}

#[test]
fn a_repeated_letter_walks_its_names_unless_a_name_repeats_it_too() {
    assert_eq!(target("bb", Some(3)), Some(5));
    assert_eq!(target("bbb", Some(5)), Some(3));
    assert_eq!(target("aa", Some(1)), Some(0));
}

#[test]
fn a_letter_with_one_name_stays_on_it() {
    assert_eq!(jump_target("o", ["one"].into_iter(), Some(0)), Some(0));
}

#[test]
fn a_pause_starts_a_new_name() {
    let mut typing = TypeAhead::default();
    let start = Instant::now();
    assert!(!typing.is_typing(start));
    assert_eq!(typing.push('a', start), "a");
    let soon = start + PAUSE / 2;
    assert!(typing.is_typing(soon));
    assert_eq!(typing.push('v', soon), "av");
    let later = soon + PAUSE;
    assert!(!typing.is_typing(later));
    assert_eq!(typing.push('b', later), "b");
    typing.clear();
    assert!(!typing.is_typing(later));
}
