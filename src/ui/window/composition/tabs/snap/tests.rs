// SPDX-License-Identifier: MIT

use super::Side;

#[test]
fn the_nearest_edge_decides_the_side() {
    let (w, h) = (1000.0, 600.0);
    assert_eq!(Side::at(50.0, 300.0, w, h), Side::Left);
    assert_eq!(Side::at(950.0, 300.0, w, h), Side::Right);
    assert_eq!(Side::at(500.0, 20.0, w, h), Side::Top);
    assert_eq!(Side::at(500.0, 580.0, w, h), Side::Bottom);
    assert_eq!(
        Side::at(0.0, 0.0, 0.0, 0.0),
        Side::Left,
        "an unsized area does not panic"
    );
}

#[test]
fn left_and_top_put_the_dragged_tab_first() {
    assert!(Side::Left.leads() && Side::Top.leads());
    assert!(!Side::Right.leads() && !Side::Bottom.leads());
    assert_eq!(Side::Top.orientation(), gtk::Orientation::Vertical);
    assert_eq!(Side::Right.orientation(), gtk::Orientation::Horizontal);
}
