// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn a_window_follows_the_drives_speed_within_its_bounds() {
    const MIB: u64 = 1 << 20;
    for (case, window, took, expected) in [
        ("a slow drive keeps the smallest window", 4, 4_000, 4),
        ("a slowing drive shrinks it", 64, 2_000, 16),
        ("a steady drive keeps it", 32, 500, 32),
        ("a fast drive grows it a step at a time", 4, 1, 16),
        ("a very fast drive stops at the largest", 256, 10, 256),
    ] {
        let next = next_window(window * MIB, window * MIB, Duration::from_millis(took));
        assert_eq!(next, expected * MIB, "{case}");
    }
}
