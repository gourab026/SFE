// SPDX-License-Identifier: MIT

use gtk::graphene::{Point, Rect};

use super::{Side, band_at, is_off_the_edges, level_with};

#[test]
fn a_drag_is_armed_only_off_the_edges_of_the_files() {
    let area = Rect::new(200.0, 50.0, 800.0, 500.0);
    for (x, y, off) in [
        (205.0, 300.0, false),
        (995.0, 300.0, false),
        (600.0, 55.0, false),
        (600.0, 545.0, false),
        (600.0, 300.0, true),
        (190.0, 300.0, false),
        (600.0, 45.0, false),
    ] {
        assert_eq!(
            is_off_the_edges(&area, &Point::new(x, y)),
            off,
            "at {x}, {y}"
        );
    }
}

#[test]
fn every_edge_is_looked_up_where_the_pointer_would_reach_it() {
    let area = Rect::new(200.0, 50.0, 800.0, 500.0);
    for (x, y) in [(600.0, 300.0), (10.0, 10.0), (1200.0, 900.0)] {
        for side in [Side::Left, Side::Right, Side::Top, Side::Bottom] {
            let point = level_with(&area, side, &Point::new(x, y));
            assert!(
                band_at(&area, side).contains_point(&point),
                "{side:?} from {x}, {y}"
            );
        }
    }
    let level = level_with(&area, Side::Right, &Point::new(600.0, 300.0));
    assert_eq!(level.y(), 300.0);
}
