// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn the_score_names_the_next_better_grade() {
    for (points, expected) in [
        (0, "0 of 100. D starts at 25."),
        (25, "25 of 100. C starts at 50."),
        (69, "69 of 100. B starts at 70."),
        (89, "89 of 100. A starts at 90."),
        (90, "90 of 100"),
    ] {
        assert_eq!(score(points), expected);
    }
}
