// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn four_panes_fill_up_with_the_tabs_after_the_shown_ones_and_then_before() {
    assert_eq!(joining(&[1, 2, 3, 4, 5], &[2]), [3, 4, 5]);
    assert_eq!(joining(&[1, 2, 3, 4, 5], &[4]), [5, 1, 2]);
    assert_eq!(joining(&[1, 2, 3, 4, 5], &[1, 4]), [5, 2]);
    assert_eq!(joining(&[1, 2], &[1]), [2], "the rest open as new tabs");
}

#[test]
fn growing_to_four_keeps_the_shown_panes_in_place() {
    assert_eq!(
        grown(PaneLayout::SideBySide, &[1, 2], &[3, 4]),
        [1, 2, 3, 4]
    );
    assert_eq!(grown(PaneLayout::Stacked, &[1, 2], &[3, 4]), [1, 3, 2, 4]);
    assert_eq!(grown(PaneLayout::One, &[1], &[2, 3, 4]), [1, 2, 3, 4]);
}

#[test]
fn two_panes_keep_the_active_one_and_its_neighbour() {
    let panes = [1, 2, 3, 4];
    for (active, layout, kept) in [
        (1, PaneLayout::SideBySide, [1, 2]),
        (4, PaneLayout::SideBySide, [3, 4]),
        (2, PaneLayout::Stacked, [2, 4]),
        (3, PaneLayout::Stacked, [1, 3]),
    ] {
        assert_eq!(
            narrowed(&panes, active, layout),
            kept,
            "{active} {layout:?}"
        );
    }
}

#[test]
fn a_tab_dropped_on_a_pane_takes_its_place_and_panes_trade_theirs() {
    assert_eq!(placed(&[1, 2, 3, 4], 9, 3), [1, 2, 9, 4]);
    assert_eq!(placed(&[1, 2, 3, 4], 1, 4), [4, 2, 3, 1]);
}

#[test]
fn closing_a_pane_leaves_two_that_include_the_active_one() {
    let panes = [1, 2, 3, 4];
    for (closed, active, layout, kept, next) in [
        (1, 1, PaneLayout::SideBySide, [3, 4], 3),
        (4, 4, PaneLayout::SideBySide, [1, 2], 2),
        (1, 3, PaneLayout::SideBySide, [3, 4], 3),
        (1, 2, PaneLayout::Stacked, [2, 4], 2),
    ] {
        let left = without(&panes, closed, active).expect("two panes stay");
        assert_eq!(
            (left.layout, left.panes.as_slice(), left.next),
            (layout, kept.as_slice(), next),
            "closing {closed} with {active} active"
        );
    }
    assert!(
        without(&[1, 2], 1, 1).is_none(),
        "half of a pair ends the split"
    );
}

#[test]
fn four_panes_need_room_for_each_at_the_text_size_in_use() {
    assert!(fits_four(900, 600, 1.0));
    assert!(!fits_four(600, 600, 1.0));
    assert!(!fits_four(900, 380, 1.0));
    assert!(!fits_four(900, 600, 1.5));
}
