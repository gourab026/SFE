// SPDX-License-Identifier: MIT

use super::*;

#[test]
fn spreads_give_every_folder_its_own_color() {
    let base = Rgb::parse("#0090ff");
    for spread in [Spread::Rainbow, Spread::Similar, Spread::Shades] {
        let colors: std::collections::HashSet<_> = (0..8)
            .map(|index| spread_color(base, spread, f64::from(index) / 7.0, 8).hex())
            .collect();
        assert_eq!(colors.len(), 8);
    }
}
