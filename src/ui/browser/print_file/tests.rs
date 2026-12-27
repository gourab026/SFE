// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn a_picture_fills_the_page_without_being_stretched_or_cut() {
    for (page, picture) in [
        ((500.0, 700.0), (4000.0, 3000.0)),
        ((500.0, 700.0), (10.0, 900.0)),
        ((700.0, 500.0), (7.0, 5.0)),
    ] {
        let place = placement(page, picture);
        let size = (picture.0 * place.scale, picture.1 * place.scale);
        let fits = |length: f64, room: f64| length <= room + 1e-6;
        assert!(fits(size.0, page.0) && fits(size.1, page.1));
        assert!(
            fits(page.0, size.0) || fits(page.1, size.1),
            "as large as it can be"
        );
        assert!((place.x * 2.0 + size.0 - page.0).abs() < 1e-6);
        assert!((place.y * 2.0 + size.1 - page.1).abs() < 1e-6);
    }
}
