// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn a_tick_says_whether_all_some_or_none_is_taken() {
    for (ticks, expected) in [
        (vec![], Ticked::None),
        (vec![false, false], Ticked::None),
        (vec![true, false], Ticked::Some),
        (vec![true, true], Ticked::All),
    ] {
        assert_eq!(Ticked::of(ticks.clone()), expected, "{ticks:?}");
    }
}
