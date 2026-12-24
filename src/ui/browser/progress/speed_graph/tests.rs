// SPDX-License-Identifier: MIT

use super::{LINE_WIDTH, MIN_SPAN, curve_points, squares::column_heights};

#[test]
fn the_newest_speed_is_at_the_right_and_the_fastest_at_the_top() {
    let points = curve_points([5.0, 10.0, 0.0].into_iter(), (390.0, 40.0));
    let step = 390.0 / (MIN_SPAN - 1) as f64;
    assert_eq!(points.len(), 3);
    assert_eq!(points[2], (390.0, 40.0 - LINE_WIDTH));
    assert_eq!(points[1], (390.0 - step, LINE_WIDTH));
    assert_eq!(points[0], (390.0 - 2.0 * step, 20.0));
}

#[test]
fn nothing_is_drawn_before_two_speeds_or_while_stalled() {
    assert!(curve_points([5.0].into_iter(), (100.0, 40.0)).is_empty());
    assert!(curve_points([0.0, 0.0].into_iter(), (100.0, 40.0)).is_empty());
}

#[test]
fn squares_show_the_newest_speeds_and_leave_only_a_standstill_empty() {
    let speeds = [900.0, 100.0, 50.0, 0.0, 1.0];
    assert_eq!(column_heights(speeds.into_iter(), 4, 7), [7, 4, 0, 1]);
    assert_eq!(column_heights(speeds.into_iter(), 9, 7), [7, 1, 1, 0, 1]);
    assert!(column_heights([5.0].into_iter(), 9, 7).is_empty());
    assert!(column_heights([0.0, 0.0].into_iter(), 9, 7).is_empty());
}
