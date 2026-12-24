// SPDX-License-Identifier: MIT

use super::*;
use crate::test_support::{gtk_test, present_window};

#[test]
fn a_share_rounds_to_whole_blocks_and_never_hides_a_start() {
    for (total, share, filled) in [
        (28, 0.0, 0),
        (28, 0.001, 1),
        (28, 0.5, 14),
        (28, 0.52, 15),
        (28, 1.0, 28),
        (1, 0.4, 1),
    ] {
        assert_eq!(filled_blocks(total, share), filled, "{share} of {total}");
    }
}

#[test]
fn a_bar_without_a_total_moves_one_group_of_blocks_along_and_around() {
    let moving = |step: i64| {
        (0..10)
            .filter(|index| is_moving_block(*index, 10, step * STEP_MICROSECONDS))
            .collect::<Vec<_>>()
    };
    assert_eq!(moving(0), [0, 1, 2, 3]);
    assert_eq!(moving(1), [1, 2, 3, 4]);
    assert_eq!(moving(8), [0, 1, 8, 9]);
    assert_eq!(moving(10), moving(0));
}

#[test]
fn blocks_follow_the_bar_between_known_and_unknown_totals_and_its_visibility() {
    gtk_test(
        "ui::block_bar::tests::blocks_follow_the_bar_between_known_and_unknown_totals_and_its_visibility",
        || {
            let bar = gtk::ProgressBar::new();
            bar.set_visible(false);
            let shown = with_blocks(&bar);
            let window = gtk::Window::builder().child(&shown).build();
            present_window(&window);
            assert!(!shown.is_visible());
            bar.set_visible(true);
            assert!(shown.is_visible());

            let blocks = bar.next_sibling().expect("blocks over the bar");
            pulse(&bar);
            assert!(blocks.has_css_class(PULSING));
            bar.set_fraction(0.5);
            assert!(!blocks.has_css_class(PULSING));
            assert_eq!(share(bar.upcast_ref()), 0.5);
            window.destroy();
        },
    );
}
