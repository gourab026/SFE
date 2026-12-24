// SPDX-License-Identifier: MIT

use super::css;

const RULES: &str = "
window { font-size: 13px; }
/* a comment with font-size: 0.1em; */
.tiny { color: red; font-size: 0.65em; }
.pixels { font-size: 10px; }
.title { font-size: 1.1em; }
";

#[test]
fn small_sizes_are_raised_and_the_rest_repeat_in_order() {
    assert_eq!(
        css(RULES, 16.0),
        ".tiny { font-size: 12.000px; }\n.pixels { font-size: 12.000px; }\n.title { font-size: 1.1em; }\n"
    );
}

#[test]
fn a_smaller_text_size_preference_lowers_the_minimum() {
    let small = css(RULES, 7.0);
    assert!(small.contains(".tiny { font-size: 6.000px; }"), "{small}");
}
