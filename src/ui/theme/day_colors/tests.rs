// SPDX-License-Identifier: MIT

use super::*;
use crate::ui::theme::{generated_css::contrast, library::builtins};

#[test]
fn the_date_on_every_day_can_be_read_in_every_theme() {
    for theme in builtins() {
        for fill in fills(&theme.tokens) {
            let text = text_on(&fill, &theme.tokens);
            let found = contrast(&text, &fill).expect("a colour");
            assert!(
                found >= 4.5,
                "{text} on {fill} in {}: {found:.2}",
                theme.tokens.name
            );
        }
    }
}
